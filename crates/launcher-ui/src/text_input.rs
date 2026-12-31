use gpui::KeyDownEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextFieldId {
    LibrarySearch,
    SteamPath,
    GogInstallDir,
    EpicInstallDir,
    AuthCode,
    GameLaunchArgs,
    GameWinePrefix,
}

#[derive(Debug, Clone, Default)]
pub struct TextFieldState {
    pub active_field: Option<TextFieldId>,
}

impl TextFieldState {
    pub fn is_active(&self, id: TextFieldId) -> bool {
        self.active_field == Some(id)
    }

    pub fn focus(&mut self, id: TextFieldId) {
        self.active_field = Some(id);
    }

    pub fn blur(&mut self) {
        self.active_field = None;
    }
}

/// Applies a GPUI KeyDownEvent to an editable String. Returns `true` if handled.
pub fn handle_text_key_event(
    buf: &mut String,
    event: &KeyDownEvent,
    clipboard_text: Option<String>,
) -> bool {
    let ks = &event.keystroke;
    let key = ks.key.as_str();

    if (ks.modifiers.control || ks.modifiers.platform) && key.eq_ignore_ascii_case("v") {
        if let Some(clip) = clipboard_text {
            buf.push_str(&clip.replace(['\r', '\n'], ""));
        }
        return true;
    }

    if (ks.modifiers.control || ks.modifiers.platform) && key.eq_ignore_ascii_case("a") {
        // Select-all shortcut followed by backspace/delete clears cleanly; here Ctrl+U clears too.
        return true;
    }

    if (ks.modifiers.control || ks.modifiers.platform) && key.eq_ignore_ascii_case("u") {
        buf.clear();
        return true;
    }

    match key {
        "backspace" => {
            buf.pop();
            true
        }
        "delete" => {
            buf.clear();
            true
        }
        "space" => {
            if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
                buf.push(' ');
                return true;
            }
            false
        }
        _ => {
            if !ks.modifiers.control && !ks.modifiers.alt && !ks.modifiers.platform {
                if let Some(ch) = &ks.key_char
                    && !ch.chars().any(|c| c.is_control())
                {
                    buf.push_str(ch);
                    return true;
                }
                if key.len() == 1 && !key.chars().any(|c| c.is_control()) {
                    buf.push_str(key);
                    return true;
                }
            }
            false
        }
    }
}
