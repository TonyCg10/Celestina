#!/usr/bin/env python3
"""Test accounts and items in a local Vaultwarden for Berilo's vault tests.

  fixture.py <base-url> <email> <password> <kdf> <items-json> <database>
  fixture.py <base-url> <email> <password> <kdf> get <item-id>
  fixture.py <base-url> <email> <password> <kdf> touch <item-id>
  fixture.py <base-url> <email> <password> <kdf> key -
  fixture.py <base-url> <email> <password> <kdf> join <item-name>
  fixture.py <base-url> <email> <password> <kdf> rekey <database>

kdf: "argon2id", "pbkdf2" (600000) or "pbkdf2-weak" (100000, set in
the server's SQLite file <database>). items-json is
a list of {name, user, password, uris, totp, macless}, and for the item
commands also {notes, folder, favorite, reprompt, fields, own_key, passkey,
attachment, org}. Prints nothing on success. "get" prints the item as the
server answers it; "touch" flips its favourite, as another device would.
"key" prints the account's user key in hex; "join" puts one login in a new
organisation. "rekey" protects the user key with the master password
"<password>-nueva" in the SQLite file, as a change of it leaves the account;
the server's own login still takes the old one, so that this device syncs.
Test data only: never point it at a real server.
"""

import base64
import hashlib
import hmac
import json
import os
import sqlite3
import sys
import urllib.parse
import urllib.request
import uuid

from cryptography.hazmat.primitives import hashes, padding, serialization
from cryptography.hazmat.primitives.asymmetric import padding as asymmetric_padding, rsa
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from cryptography.hazmat.primitives.kdf.argon2 import Argon2id
from cryptography.hazmat.primitives.kdf.hkdf import HKDFExpand

b64 = lambda b: base64.b64encode(b).decode()


def master_key(password, email, kdf):
    if kdf == "argon2id":
        salt = hashlib.sha256(email.encode()).digest()
        return Argon2id(salt=salt, length=32, iterations=3, lanes=4, memory_cost=64 * 1024).derive(password.encode())
    return hashlib.pbkdf2_hmac("sha256", password.encode(), email.encode(), 600000, 32)


def expand(key, info):
    return HKDFExpand(algorithm=hashes.SHA256(), length=32, info=info).derive(key)


def enc(data, enc_key, mac_key, macless=False):
    iv = os.urandom(16)
    padder = padding.PKCS7(128).padder()
    padded = padder.update(data) + padder.finalize()
    e = Cipher(algorithms.AES(enc_key), modes.CBC(iv)).encryptor()
    ct = e.update(padded) + e.finalize()
    if macless:
        return f"2.{b64(iv)}|{b64(ct)}"
    mac = hmac.new(mac_key, iv + ct, hashlib.sha256).digest()
    return f"2.{b64(iv)}|{b64(ct)}|{b64(mac)}"


def dec(text, enc_key, mac_key):
    """The plain bytes, or None under another key."""
    iv, ct, mac = (base64.b64decode(p) for p in text.split(".", 1)[1].split("|"))
    if not hmac.compare_digest(mac, hmac.new(mac_key, iv + ct, hashlib.sha256).digest()):
        return None
    d = Cipher(algorithms.AES(enc_key), modes.CBC(iv)).decryptor()
    unpadder = padding.PKCS7(128).unpadder()
    return unpadder.update(d.update(ct) + d.finalize()) + unpadder.finalize()


def call(url, body=None, form=None, token=None, method="POST"):
    # Vaultwarden 1.38 refuses a login that names no client version.
    headers = {"Bitwarden-Client-Version": "2024.12.0"}
    data = None
    if body is not None:
        data = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
    if form is not None:
        data = urllib.parse.urlencode(form).encode()
        headers["Content-Type"] = "application/x-www-form-urlencoded"
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=30) as r:
        raw = r.read()
        return json.loads(raw) if raw else None


def call_raw(url, body):
    req = urllib.request.Request(url, data=json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=30) as r:
        return r.read().decode().strip().strip('"')


def log_in(base, email, pw_hash):
    return call(base + "/identity/connect/token", form={
        "grant_type": "password", "username": email, "password": pw_hash,
        "scope": "api offline_access", "client_id": "cli", "deviceType": "8",
        "deviceIdentifier": str(uuid.uuid4()), "deviceName": "berilo-test",
    })["access_token"]


def organisation(base, token, email, public):
    """A new organisation with one collection: its id, its key, the collection."""
    org_key = os.urandom(64)
    oaep = asymmetric_padding.OAEP(asymmetric_padding.MGF1(hashes.SHA1()), hashes.SHA1(), None)
    o_enc, o_mac = org_key[:32], org_key[32:]
    org = call(base + "/api/organizations", token=token, body={
        "name": "Org", "billingEmail": email, "planType": 0,
        "key": "4." + b64(public.encrypt(org_key, oaep)),
        "collectionName": enc(b"Todo", o_enc, o_mac),
    })["id"]
    collections = call(f"{base}/api/organizations/{org}/collections", token=token, method="GET")
    return org, org_key, collections["data"][0]["id"]


def add_item(base, token, item, keys, user_id, org):
    """One login; `keys` are its owner's (the user's or the organisation's)."""
    m = item.get("macless", False)
    u_enc, u_mac = keys[:32], keys[32:]
    own = os.urandom(64) if item.get("own_key") else None
    i_enc, i_mac = (own[:32], own[32:]) if own else (u_enc, u_mac)
    e = lambda s: enc(s.encode(), i_enc, i_mac, m) if s is not None else None
    folder = None
    if item.get("folder"):
        folder = call(base + "/api/folders", token=token,
                      body={"name": enc(item["folder"].encode(), u_enc, u_mac)})["id"]
    uri = lambda u: {"uri": e(u), "match": 1 if own else None,
                     "uriChecksum": e(b64(hashlib.sha256(u.encode()).digest())) if own else None}
    cipher = {
        "type": 1, "name": e(item["name"]), "notes": e(item.get("notes")),
        "favorite": item.get("favorite", False), "reprompt": item.get("reprompt", 0),
        "folderId": folder, "organizationId": org and org[0], "encryptedFor": user_id,
        "key": enc(own, u_enc, u_mac) if own else None,
        "fields": [{"type": f["type"], "name": e(f["name"]), "value": e(f.get("value")),
                    "linkedId": f.get("linkedId")} for f in item.get("fields", [])],
        "login": {
            "username": e(item.get("user")), "password": e(item.get("password")),
            "totp": e(item.get("totp")), "uris": [uri(u) for u in item.get("uris", [])],
        },
    }
    if item.get("passkey"):
        cipher["login"]["fido2Credentials"] = [{
            "credentialId": e(str(uuid.uuid4())), "keyType": e("public-key"),
            "keyAlgorithm": e("ECDSA"), "keyCurve": e("P-256"), "keyValue": e("bm90LWEta2V5"),
            "rpId": e("banco.example"), "rpName": e("Banco"), "userHandle": e("dG9uaQ"),
            "userName": e("toni"), "counter": e("0"), "discoverable": e("true"),
            "creationDate": "2026-01-02T03:04:05.000Z",
        }]
    if org:
        made = call(base + "/api/ciphers/create", token=token,
                    body={"cipher": cipher, "collectionIds": [org[2]]})
    else:
        made = call(base + "/api/ciphers", token=token, body=cipher)
    if item.get("attachment"):
        call(f"{base}/api/ciphers/{made['id']}/attachment/v2", token=token, body={
            "key": enc(os.urandom(64), i_enc, i_mac), "fileName": e("contrato.pdf"), "fileSize": 3})


def touch(base, token, item):
    raw = call(f"{base}/api/ciphers/{item}", token=token, method="GET")
    raw["favorite"] = not raw["favorite"]
    for key in ("attachments", "data"):
        raw.pop(key, None)
    call(f"{base}/api/ciphers/{item}", token=token, body=raw, method="PUT")


def join(base, token, email, name):
    user_id = call(base + "/api/accounts/profile", token=token, method="GET")["id"]
    public = call(f"{base}/api/users/{user_id}/public-key", token=token, method="GET")["publicKey"]
    org = organisation(base, token, email, serialization.load_der_public_key(base64.b64decode(public)))
    add_item(base, token, {"name": name, "user": "org", "password": "s3cr3t-join"}, org[1], user_id, org)


def rekey(database, email, mk, protected):
    new = master_key(sys.argv[3] + "-nueva", email, sys.argv[4])
    # A second change starts from the first one.
    user_key = next(k for k in (dec(protected, expand(m, b"enc"), expand(m, b"mac")) for m in (mk, new)) if k)
    protected = enc(user_key, expand(new, b"enc"), expand(new, b"mac"))
    with sqlite3.connect(database, timeout=10) as db:
        changed = db.execute("UPDATE users SET akey = ? WHERE email = ?", (protected, email))
        if changed.rowcount != 1:
            sys.exit("the account was not found")


def main():
    base, email, password, kdf, items, database = sys.argv[1:7]
    email = email.lower()
    mk = master_key(password, email, kdf)
    pw_hash = b64(hashlib.pbkdf2_hmac("sha256", mk, password.encode(), 1, 32))
    if items in ("get", "touch", "key", "join", "rekey"):
        token = log_in(base, email, pw_hash)
        if items == "touch":
            touch(base, token, database)
        elif items == "join":
            join(base, token, email, database)
        elif items in ("key", "rekey"):
            protected = call(base + "/api/accounts/profile", token=token, method="GET")["key"]
            if items == "key":
                print(dec(protected, expand(mk, b"enc"), expand(mk, b"mac")).hex())
            else:
                rekey(database, email, mk, protected)
        else:
            print(json.dumps(call(f"{base}/api/ciphers/{database}", token=token, method="GET")))
        return
    s_enc, s_mac = expand(mk, b"enc"), expand(mk, b"mac")
    user_key = os.urandom(64)
    u_enc, u_mac = user_key[:32], user_key[32:]
    private = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    public_der = private.public_key().public_bytes(
        serialization.Encoding.DER, serialization.PublicFormat.SubjectPublicKeyInfo)
    private_der = private.private_bytes(
        serialization.Encoding.DER, serialization.PrivateFormat.PKCS8, serialization.NoEncryption())
    verify = call_raw(base + "/identity/accounts/register/send-verification-email",
                      {"email": email, "name": "test", "receiveMarketingEmails": False})
    body = {
        "email": email,
        "emailVerificationToken": verify,
        "masterPasswordHash": pw_hash,
        "masterPasswordHint": None,
        "userSymmetricKey": enc(user_key, s_enc, s_mac),
        "userAsymmetricKeys": {"publicKey": b64(public_der), "encryptedPrivateKey": enc(private_der, u_enc, u_mac)},
    }
    if kdf == "argon2id":
        body.update({"kdf": 1, "kdfIterations": 3, "kdfMemory": 64, "kdfParallelism": 4})
    else:
        body.update({"kdf": 0, "kdfIterations": 600000})
    call(base + "/identity/accounts/register/finish", body=body)
    token = log_in(base, email, pw_hash)
    claims = token.split(".")[1]
    user_id = json.loads(base64.urlsafe_b64decode(claims + "=" * (-len(claims) % 4)))["sub"]
    org = None
    for item in json.loads(items):
        if item.get("org"):
            org = org or organisation(base, token, email, private.public_key())
            add_item(base, token, item, org[1], user_id, org)
        else:
            add_item(base, token, item, user_key, user_id, None)
    if kdf == "pbkdf2-weak":
        # Vaultwarden refuses to register one: its database says so instead,
        # as a hostile server would.
        with sqlite3.connect(database, timeout=10) as db:
            changed = db.execute("UPDATE users SET client_kdf_iter = 100000 WHERE email = ?", (email,))
            if changed.rowcount != 1:
                sys.exit("the weak account was not found")


if __name__ == "__main__":
    main()
