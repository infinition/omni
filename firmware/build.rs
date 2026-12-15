use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;

fn parse_flat_json(src: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('"') {
            continue;
        }
        let Some(colon) = trimmed.find(':') else {
            continue;
        };
        let key_part = trimmed[..colon].trim().trim_matches('"');
        let mut val_part = trimmed[colon + 1..].trim();
        if val_part.ends_with(',') {
            val_part = &val_part[..val_part.len() - 1];
        }
        let val_part = val_part.trim().trim_matches('"');
        map.insert(key_part.to_string(), val_part.to_string());
    }
    map
}

fn to_pascal(key: &str) -> String {
    let mut out = String::new();
    for part in key.split('_') {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

fn main() {
    println!("cargo:rerun-if-changed=../locales/en.json");
    println!("cargo:rerun-if-changed=../locales/fr.json");

    let en_raw = fs::read_to_string("../locales/en.json").expect("read locales/en.json");
    let fr_raw = fs::read_to_string("../locales/fr.json").expect("read locales/fr.json");
    let en = parse_flat_json(&en_raw);
    let fr = parse_flat_json(&fr_raw);

    assert_eq!(
        en.keys().collect::<Vec<_>>(),
        fr.keys().collect::<Vec<_>>(),
        "locales/en.json and locales/fr.json keys must match"
    );

    let mut code = String::new();
    code.push_str("#[derive(Clone, Copy, PartialEq, Eq)]\n");
    code.push_str("pub enum Lang {\n    En,\n    Fr,\n}\n\n");
    code.push_str("#[derive(Clone, Copy, PartialEq, Eq)]\n");
    code.push_str("#[allow(dead_code)]\n");
    code.push_str("pub enum TextKey {\n");
    for k in en.keys() {
        code.push_str(&format!("    {},\n", to_pascal(k)));
    }
    code.push_str("}\n\n");
    code.push_str("pub fn tr(lang: Lang, key: TextKey) -> &'static str {\n");
    code.push_str("    match (lang, key) {\n");
    for (k, v) in &en {
        let var = to_pascal(k);
        code.push_str(&format!("        (Lang::En, TextKey::{}) => {:?},\n", var, v));
    }
    for (k, v) in &fr {
        let var = to_pascal(k);
        code.push_str(&format!("        (Lang::Fr, TextKey::{}) => {:?},\n", var, v));
    }
    code.push_str("    }\n}\n");

    let out_dir = env::var("OUT_DIR").unwrap();
    fs::write(Path::new(&out_dir).join("i18n_generated.rs"), code).unwrap();
}
