//! The hyprctl emitter — the compositor's window decoration as one
//! `hyprctl eval` line. Hyprland 0.57 reads its config through Lua and has
//! no `keyword` request, so the two border colours are set through
//! `hl.config`, keyed by their dotted option names; [`hl_config`] and
//! [`lua_rgb`] build that call, and the live stage (`live::apply_live`)
//! sends the same form. Byte-order-sensitive: the CLI joins the argv
//! shell-quoted and the golden is byte-compared, so [`shell_quote`] lives
//! here (it IS part of the emitted bytes, ported from the Node CLI's
//! `shellQuote`).

use crate::theme::emit::{EmitError, EmitOpts, EmitOutput, Emitter};
use crate::theme::resolve::Resolved;
use crate::theme::schema;

/// `emitHyprctl` — one `hyprctl eval` line that sets the two border colours
/// (active, then inactive).
pub struct Hyprctl;

impl Emitter for Hyprctl {
    fn target(&self) -> &'static str {
        "hyprctl"
    }

    fn emit(&self, r: &Resolved, _o: &EmitOpts) -> Result<EmitOutput, EmitError> {
        Ok(EmitOutput::Lines(emit_hyprctl(r)))
    }
}

/// One `hl.config` call setting each dotted Hyprland option to its Lua
/// value, in the order given: `hl.config({["general.gaps_in"] = 4})`. The
/// names are this crate's own, and every value is a typed number, a Lua
/// boolean or a [`lua_rgb`] colour, so nothing a notes file says is written
/// into it as is.
pub fn hl_config(options: &[(&str, String)]) -> String {
    let fields: Vec<String> =
        options.iter().map(|(option, value)| format!(r#"["{option}"] = {value}"#)).collect();
    format!("hl.config({{{}}})", fields.join(", "))
}

/// `#RRGGBB` (or bare `RRGGBB`) → the Lua string Hyprland reads a colour
/// from, `"rgb(RRGGBB)"`; `None` for anything else. The string lands in Lua
/// the compositor runs, so only a clean six-digit hex colour
/// (`schema::is_hex`) reaches it.
pub fn lua_rgb(hex: &str) -> Option<String> {
    schema::is_hex(hex).then(|| format!(r#""rgb({})""#, hex.trim_start_matches('#')))
}

pub fn emit_hyprctl(r: &Resolved) -> Vec<Vec<String>> {
    let get = |k: &str| {
        r.window
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let options: Vec<(&str, String)> = [
        ("general.col.active_border", "border"),
        ("general.col.inactive_border", "borderInactive"),
    ]
    .into_iter()
    .filter_map(|(option, field)| lua_rgb(&get(field)).map(|value| (option, value)))
    .collect();
    vec![vec!["hyprctl".to_string(), "eval".to_string(), hl_config(&options)]]
}

/// The Node CLI's `shellQuote`: safe-char classes pass through unquoted,
/// anything else gets single-quoted with `'\''` escapes. This join is part
/// of the emitted byte contract, so it is the engine's, not the CLI's.
pub fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "_.:/=()-".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

/// Render argv lines as one shell-ready command per line (the CLI's stdout
/// bytes for `emit hyprctl` — and the golden's).
pub fn render_lines(cmds: &[Vec<String>]) -> String {
    let mut out = String::new();
    for argv in cmds {
        let quoted: Vec<String> = argv.iter().map(|a| shell_quote(a)).collect();
        out.push_str(&quoted.join(" "));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::resolve::resolve;
    use serde_json::Value;

    fn resolved(fixture: &str) -> Resolved {
        let raw = std::fs::read_to_string(format!("tests/fixtures/{fixture}")).unwrap();
        let container: Value = serde_json::from_str(&raw).unwrap();
        resolve(&container).unwrap()
    }

    #[test]
    fn hyprctl_emits_one_eval_line_setting_both_border_colours() {
        assert_eq!(
            emit_hyprctl(&resolved("valid.json")),
            vec![vec![
                "hyprctl".to_string(),
                "eval".to_string(),
                concat!(
                    r#"hl.config({["general.col.active_border"] = "rgb(89b4fa)", "#,
                    r#"["general.col.inactive_border"] = "rgb(1e1e2e)"})"#,
                )
                .to_string(),
            ]]
        );
    }

    #[test]
    fn a_window_colour_that_is_not_hex_never_reaches_the_lua() {
        let mut r = resolved("valid.json");
        for (key, value) in r.window.iter_mut() {
            if key.as_str() == "border" {
                *value = r#"89b4fa"}) os.execute("touch /tmp/pwned") --"#.to_string();
            }
        }
        assert_eq!(
            emit_hyprctl(&r)[0][2],
            r#"hl.config({["general.col.inactive_border"] = "rgb(1e1e2e)"})"#
        );
    }

    #[test]
    fn lua_rgb_takes_only_a_clean_hex_colour() {
        assert_eq!(lua_rgb("#89b4fa").as_deref(), Some(r#""rgb(89b4fa)""#));
        assert_eq!(lua_rgb("89b4fa").as_deref(), Some(r#""rgb(89b4fa)""#));
        for bad in ["#89b4f", "#89b4fa00", "rgb(89b4fa)", "89b4fa\"", ""] {
            assert_eq!(lua_rgb(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hl_config_keys_each_option_by_its_dotted_name() {
        let options = [
            ("general.gaps_in", "4".to_string()),
            ("decoration.blur.enabled", "false".to_string()),
        ];
        assert_eq!(
            hl_config(&options),
            r#"hl.config({["general.gaps_in"] = 4, ["decoration.blur.enabled"] = false})"#
        );
        assert_eq!(hl_config(&[]), "hl.config({})");
    }

    #[test]
    fn hyprctl_output_matches_golden_bytes_for_all_valid_fixtures() {
        for fix in ["valid", "valid-hot", "valid-base16"] {
            let cmds = emit_hyprctl(&resolved(&format!("{fix}.json")));
            let golden =
                std::fs::read_to_string(format!("tests/goldens/{fix}.emit-hyprctl.golden"))
                    .unwrap();
            assert_eq!(
                render_lines(&cmds),
                golden,
                "{fix}: hyprctl output must match its golden byte for byte"
            );
        }
    }

    #[test]
    fn shell_quote_passes_safe_characters_unquoted() {
        assert_eq!(shell_quote("hyprctl"), "hyprctl");
        assert_eq!(shell_quote("rgb(89b4fa)"), "rgb(89b4fa)");
        assert_eq!(shell_quote("general:col.active_border"), "general:col.active_border");
    }

    #[test]
    fn shell_quote_wraps_hostile_characters() {
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(shell_quote(""), "''");
    }
}
