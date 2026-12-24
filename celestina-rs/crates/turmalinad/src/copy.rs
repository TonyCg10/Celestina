// language-contract: product-copy
//! The words a person reads from the daemon: the low-battery notification
//! (the approved bar preview's strings).

/// The notification's app name and its button.
pub(crate) const APP_NAME: &str = "Turmalina";
pub(crate) const OPEN: &str = "Abrir Turmalina";
pub(crate) const BODY_LOW: &str = "Conviene cargarlo pronto.";
pub(crate) const BODY_VERY_LOW: &str = "Le queda poco. Conéctalo para cargarlo.";

/// "MX Keys S: batería al 20 %".
pub(crate) fn summary(name: &str, percent: u8) -> String {
    format!("{name}: batería al {percent} %")
}

#[cfg(test)]
mod tests {
    #[test]
    fn summary_reads_as_the_preview() {
        assert_eq!(
            super::summary("MX Keys S", 20),
            "MX Keys S: batería al 20 %"
        );
    }
}
