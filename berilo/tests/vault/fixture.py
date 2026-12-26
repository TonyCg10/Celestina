#!/usr/bin/env python3
"""Test accounts and items in a local Vaultwarden for Berilo's vault tests.

  fixture.py <base-url> <email> <password> <kdf> <items-json> <database>

kdf: "argon2id", "pbkdf2" (600000) or "pbkdf2-weak" (100000, set in
the server's SQLite file <database>). items-json is
a list of {name, user, password, uris, totp, macless}. Prints nothing on
success. Test data only: never point it at a real server.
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
from cryptography.hazmat.primitives.asymmetric import rsa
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


def call(url, body=None, form=None, token=None):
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
    req = urllib.request.Request(url, data=data, headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=30) as r:
        raw = r.read()
        return json.loads(raw) if raw else None


def call_raw(url, body):
    req = urllib.request.Request(url, data=json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=30) as r:
        return r.read().decode().strip().strip('"')


def main():
    base, email, password, kdf, items, database = sys.argv[1:7]
    email = email.lower()
    mk = master_key(password, email, kdf)
    pw_hash = b64(hashlib.pbkdf2_hmac("sha256", mk, password.encode(), 1, 32))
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
    token = call(base + "/identity/connect/token", form={
        "grant_type": "password", "username": email, "password": pw_hash,
        "scope": "api offline_access", "client_id": "cli", "deviceType": "8",
        "deviceIdentifier": str(uuid.uuid4()), "deviceName": "berilo-test",
    })["access_token"]
    claims = token.split(".")[1]
    user_id = json.loads(base64.urlsafe_b64decode(claims + "=" * (-len(claims) % 4)))["sub"]
    for item in json.loads(items):
        m = item.get("macless", False)
        e = lambda s, m=m: enc(s.encode(), u_enc, u_mac, m) if s is not None else None
        call(base + "/api/ciphers", token=token, body={
            "type": 1, "name": e(item["name"]), "notes": None, "favorite": False,
            "folderId": None, "organizationId": None, "encryptedFor": user_id,
            "login": {
                "username": e(item.get("user")), "password": e(item.get("password")),
                "totp": e(item.get("totp")),
                "uris": [{"uri": e(u), "match": None} for u in item.get("uris", [])],
            },
        })
    if kdf == "pbkdf2-weak":
        # Vaultwarden refuses to register one: its database says so instead,
        # as a hostile server would.
        with sqlite3.connect(database, timeout=10) as db:
            changed = db.execute("UPDATE users SET client_kdf_iter = 100000 WHERE email = ?", (email,))
            if changed.rowcount != 1:
                sys.exit("the weak account was not found")


if __name__ == "__main__":
    main()
