//! The closed set of DevTools calls ([`CdpCall`]) as protocol method names and
//! JSON parameters; nothing else reaches `ExecuteDevToolsMethod`.

use crate::seam::CdpCall;

/// The protocol method and its parameters as JSON text.
pub fn method(call: &CdpCall) -> (&'static str, String) {
    match call {
        CdpCall::EmulatedColorScheme { dark } => (
            "Emulation.setEmulatedMedia",
            format!(
                r#"{{"features":[{{"name":"prefers-color-scheme","value":"{}"}}]}}"#,
                if *dark { "dark" } else { "" }
            ),
        ),
        CdpCall::AutoDarkMode { enabled } => (
            "Emulation.setAutoDarkModeOverride",
            match enabled {
                Some(on) => format!(r#"{{"enabled":{on}}}"#),
                None => "{}".to_owned(),
            },
        ),
        CdpCall::PrintToPdf => ("Page.printToPDF", r#"{"printBackground":true}"#.to_owned()),
        CdpCall::ClearOrigin { origin } => {
            // An origin holds neither; dropped, the JSON cannot be broken.
            let origin = origin.replace(['"', '\\'], "");
            (
                "Storage.clearDataForOrigin",
                format!(r#"{{"origin":"{origin}","storageTypes":"all"}}"#),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_call_is_valid_json() {
        for call in [
            CdpCall::EmulatedColorScheme { dark: true },
            CdpCall::EmulatedColorScheme { dark: false },
            CdpCall::AutoDarkMode {
                enabled: Some(true),
            },
            CdpCall::AutoDarkMode { enabled: None },
            CdpCall::PrintToPdf,
            CdpCall::ClearOrigin {
                origin: "https://a.example\"}".into(),
            },
        ] {
            let (name, params) = method(&call);
            assert!(name.contains('.'));
            assert!(
                serde_json::from_str::<serde_json::Value>(&params).is_ok(),
                "{params}"
            );
        }
    }
}
