//! The window title, from the title's own metadata.

use std::path::Path;

pub fn window_title(title_root: &str, program_name: &str) -> String {
    std::fs::read_to_string(Path::new(title_root).join("meta").join("meta.xml"))
        .ok()
        .and_then(|xml| short_name(&xml))
        .unwrap_or_else(|| program_name.to_owned())
}

fn short_name(xml: &str) -> Option<String> {
    let element = &xml[xml.find("<shortname_en")?..];
    let text = &element[element.find('>')? + 1..];
    let text = text[..text.find('<')?].trim().replace("&amp;", "&");
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_english_short_name() {
        let xml = "<menu><shortname_ja type=\"string\">x</shortname_ja>\
                   <shortname_en type=\"string\" length=\"512\">A &amp; B</shortname_en></menu>";
        assert_eq!(short_name(xml).as_deref(), Some("A & B"));
    }

    #[test]
    fn falls_back_to_the_program_name() {
        assert_eq!(window_title("no-such-folder", "Game"), "Game");
    }
}
