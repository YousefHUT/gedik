//! Gedik'le aynı bağlantılara karışan programları tanıma.

/// Zapret'in Linux, macOS ve Windows'ta çalıştırdığı programlar.
const ZAPRET_PROGRAMS: [&str; 7] =
    ["nfqws", "nfqws2", "tpws", "dvtws", "dvtws2", "winws", "winws2"];
/// Benzer iş yapan bir Windows programının adının başı.
const SIMILAR_PREFIX: &str = "goodbye";

/// Çalışan programlar arasında Gedik'le çakışan varsa kullanıcıya gösterilecek açıklamayı verir.
pub fn explain(running: &[String]) -> Option<String> {
    let name = running.iter().find_map(|program| recognize(program))?;
    let advice = if cfg!(target_os = "linux") && name == "zapret" {
        "Önce onu kapat: sudo systemctl disable --now zapret"
    } else {
        "Önce onu kapat."
    };
    Some(format!("{name} çalışıyor. Gedik'le birlikte açılınca internet bozulur. {advice}"))
}

/// Çakışan programın görünen adını verir; program çakışmıyorsa `None` döner.
fn recognize(program: &str) -> Option<String> {
    let file = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
    let file = file.strip_suffix(".exe").unwrap_or(&file);
    if ZAPRET_PROGRAMS.contains(&file) {
        return Some("zapret".to_owned());
    }
    file.starts_with(SIMILAR_PREFIX).then(|| file.to_owned())
}

/// Tanımanın testleri.
#[cfg(test)]
mod tests {
    use super::*;

    /// Çakışan programlar yol ve uzantıyla da tanınmalı, benzer adlar karışmamalı.
    #[test]
    fn recognizes_conflicting_programs() {
        let explain =
            |names: &[&str]| explain(&names.iter().map(ToString::to_string).collect::<Vec<_>>());
        for name in ["nfqws", "/opt/zapret/nfq/nfqws", "WINWS.exe", "tpws"] {
            assert!(explain(&["bash", name]).unwrap().starts_with("zapret çalışıyor"), "{name}");
        }
        assert!(explain(&["goodbye-tool.exe"]).unwrap().starts_with("goodbye-tool çalışıyor"));
        assert_eq!(explain(&["bash", "nfqws-helper", "gedik", "firefox"]), None);
    }
}
