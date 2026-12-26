//! The person's default for each kind of request (threat model 5.3, 5.4 and 11): what answers when the site has no stored decision, and which certificate errors may be passed.

use berilo_core::{permissions::Kind, site};
use berilo_engine::CertError;
use berilo_settings::{
    CertificateMemory, Certificates, ExternalApps, Guarded, Permission, Phishing, Popups,
    ScreenShare, Settings, SilenceAfter,
};
use url::Url;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub camera: Permission,
    pub microphone: Permission,
    pub notifications: Permission,
    /// `Guarded` has no "allow": no setting grants this kind by itself.
    pub clipboard_read: Guarded,
    pub screen_share: ScreenShare,
    pub popups: Popups,
    pub external_apps: ExternalApps,
    pub silence_after: SilenceAfter,
    pub phishing: Phishing,
    pub certificates: Certificates,
    pub certificate_memory: CertificateMemory,
}

impl From<&Settings> for Rules {
    fn from(values: &Settings) -> Self {
        Self {
            camera: values.camera,
            microphone: values.microphone,
            notifications: values.notifications,
            clipboard_read: values.clipboard_read,
            screen_share: values.screen_share,
            popups: values.popups,
            external_apps: values.external_apps,
            silence_after: values.silence_after,
            phishing: values.phishing,
            certificates: values.certificates,
            certificate_memory: values.certificate_memory,
        }
    }
}

impl Rules {
    /// Whether the person may pass `error` at `url`: never a final one, and
    /// only a certificate that can be told apart from the next.
    pub(crate) fn passable(
        &self,
        url: &Url,
        error: CertError,
        fingerprint: Option<[u8; 32]>,
    ) -> bool {
        let known = match error {
            CertError::Date | CertError::Name | CertError::Authority => fingerprint.is_some(),
            CertError::Final(_) => false,
        };
        known && self.cert_host(url)
    }

    /// Whether an exception may be made for the host of `url` at all.
    pub(crate) fn cert_host(&self, url: &Url) -> bool {
        match self.certificates {
            Certificates::Never => false,
            Certificates::Local => url.host().is_some_and(|h| site::is_local_host(&h)),
            Certificates::Any => url.host().is_some(),
        }
    }

    /// The default of a kind a site may be asked about. The two kinds with
    /// rules of their own are blocked here.
    pub(crate) fn of(&self, kind: Kind) -> Permission {
        match kind {
            Kind::Camera => self.camera,
            Kind::Microphone => self.microphone,
            Kind::Notifications => self.notifications,
            Kind::ClipboardRead => match self.clipboard_read {
                Guarded::Block => Permission::Block,
                Guarded::Ask => Permission::Ask,
            },
            Kind::PointerLock | Kind::ExternalProtocol => Permission::Block,
        }
    }
}
