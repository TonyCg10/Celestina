//! The closed list of DevTools calls Berilo's isolated world may make (threat model 6.7) and their JSON. `Runtime.enable` is not one: a page notices it.

use serde_json::{json, Value};

/// The name of the isolated world and of its one binding.
pub(crate) const WORLD: &str = "berilo";
pub(crate) const BINDING: &str = "beriloPost";

#[derive(Clone, Copy, Debug)]
pub(crate) enum Call<'a> {
    EnablePage,
    AddBinding,
    /// Also runs in the documents that are already there.
    AddScript {
        source: &'a str,
    },
    /// Has the documents that are there say hello, once: removed when
    /// DevTools answers.
    AddGreeting,
    RemoveScript {
        identifier: &'a str,
    },
    AttachFrames {
        on: bool,
    },
    Resume,
    LayoutMetrics,
    /// A PNG of the view as it is: the engine has made it as tall as the
    /// page. DevTools' own way past the view repeats the view (measured).
    Screenshot,
    /// `expression` is made by `Receiver::call` alone.
    Evaluate {
        context: i64,
        expression: &'a str,
    },
    /// The same call, lent the press the person made on Berilo's own control:
    /// only to float a video (6.13).
    Float {
        context: i64,
        expression: &'a str,
    },
}

/// One DevTools message to send as it is. Only this package makes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wire(String);

impl Wire {
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

fn script(source: &str) -> Value {
    json!({"source": source, "worldName": WORLD, "runImmediately": true})
}

impl Call<'_> {
    fn method(self) -> &'static str {
        match self {
            Self::EnablePage => "Page.enable",
            Self::AddBinding => "Runtime.addBinding",
            Self::AddScript { .. } | Self::AddGreeting => "Page.addScriptToEvaluateOnNewDocument",
            Self::RemoveScript { .. } => "Page.removeScriptToEvaluateOnNewDocument",
            Self::AttachFrames { .. } => "Target.setAutoAttach",
            Self::Resume => "Runtime.runIfWaitingForDebugger",
            Self::Evaluate { .. } | Self::Float { .. } => "Runtime.evaluate",
            Self::LayoutMetrics => "Page.getLayoutMetrics",
            Self::Screenshot => "Page.captureScreenshot",
        }
    }

    fn params(self) -> Value {
        match self {
            Self::EnablePage | Self::Resume | Self::LayoutMetrics => json!({}),
            Self::Screenshot => json!({"format": "png", "captureBeyondViewport": false}),
            Self::AddBinding => json!({"name": BINDING, "executionContextName": WORLD}),
            Self::AddScript { source } => script(source),
            Self::AddGreeting => script("globalThis.beriloChannel?.greet();"),
            Self::RemoveScript { identifier } => json!({"identifier": identifier}),
            Self::AttachFrames { on } => json!({
                "autoAttach": on,
                "waitForDebuggerOnStart": on,
                "flatten": true,
                "filter": [{"type": "iframe"}],
            }),
            Self::Evaluate {
                context,
                expression,
            } => json!({"contextId": context, "expression": expression, "silent": true}),
            Self::Float {
                context,
                expression,
            } => json!({
                "contextId": context,
                "expression": expression,
                "silent": true,
                "userGesture": true,
            }),
        }
    }

    /// `session` empty: the view's own.
    pub(crate) fn wire(self, id: i64, session: &str) -> Wire {
        let mut message = json!({"id": id, "method": self.method(), "params": self.params()});
        if !session.is_empty() {
            message["sessionId"] = session.into();
        }
        Wire(message.to_string())
    }
}
