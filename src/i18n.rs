//! Presentation-only Simplified Chinese catalog (`--features zh-cn`).
//! Machine identifiers, config values and user text are never rewritten.
use std::borrow::Cow;

pub fn text(input: &str) -> Cow<'_, str> {
    if !cfg!(feature = "zh-cn") {
        return Cow::Borrowed(input);
    }
    for (source, translated) in catalog() {
        if input == source {
            return Cow::Borrowed(translated);
        }
    }
    let mut best: Option<(usize, String)> = None;
    for (source, translated) in catalog() {
        if let Some(result) = expand(source, translated, input) {
            let specificity = source.len() - 2 * source.matches("{}").count();
            if best.as_ref().is_none_or(|(score, _)| specificity > *score) {
                best = Some((specificity, result));
            }
        }
    }
    if let Some((_, result)) = best {
        return Cow::Owned(result);
    }
    if input.contains('\n') {
        return Cow::Owned(input.split('\n').map(|line| text(line).into_owned()).collect::<Vec<_>>().join("\n"));
    }
    Cow::Borrowed(input)
}

fn catalog() -> impl Iterator<Item = (&'static str, &'static str)> {
    include_str!("zh-CN.tsv").lines().filter_map(|line| line.split_once('\t'))
}

// Dynamic values are copied verbatim, including paths, device and macro names.
fn expand(source: &str, translated: &str, input: &str) -> Option<String> {
    if !source.contains("{}") {
        return None;
    }
    let mut parts = source.split("{}");
    let mut rest = input.strip_prefix(parts.next()?)?;
    let mut values = Vec::new();
    let delimiters: Vec<_> = parts.collect();
    for (i, delimiter) in delimiters.iter().enumerate() {
        if i == delimiters.len() - 1 {
            values.push(rest.strip_suffix(delimiter)?);
            rest = "";
        } else {
            if delimiter.is_empty() {
                return None;
            }
            let end = rest.find(delimiter)?;
            values.push(&rest[..end]);
            rest = &rest[end + delimiter.len()..];
        }
    }
    if !rest.is_empty() {
        return None;
    }
    let mut result = String::new();
    let mut output = translated.split("{}");
    result.push_str(output.next()?);
    for value in values {
        result.push_str(value);
        result.push_str(output.next()?);
    }
    if output.next().is_some() {
        return None;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_has_unique_keys_and_matching_slots() {
        let mut keys = std::collections::HashSet::new();
        for (source, translated) in catalog() {
            assert!(keys.insert(source), "duplicate: {source}");
            assert!(!translated.is_empty(), "empty: {source}");
            assert_eq!(source.matches("{}").count(), translated.matches("{}").count(), "{source}");
        }
    }
    #[test]
    fn templates_preserve_user_values() {
        assert_eq!(expand("Program: {}", "程序：{}", "Program: C:\\Games\\Default.exe").as_deref(), Some("程序：C:\\Games\\Default.exe"));
        assert_eq!(expand("Macro: {} ({})", "宏：{}（{}）", "Macro: Default (Play once)").as_deref(), Some("宏：Default（Play once）"));
        assert!(expand("Stage {}", "档位 {}", "Not Stage 2").is_none());
        assert!(expand("{} minutes", "{} 分钟", "3 seconds").is_none());
    }
    #[test]
    fn build_selects_language_and_preserves_unknown_text() {
        assert_eq!(text("Settings"), if cfg!(feature = "zh-cn") { "设置" } else { "Settings" });
        assert_eq!(text("用户自己的宏名称"), "用户自己的宏名称");
        if cfg!(feature = "zh-cn") {
            assert_eq!(text("Stage 2  ·  Active"), "档位 2  ·  当前使用");
            assert_eq!(text("Macro: Default (Play once)"), "宏：Default（Play once）");
            assert_eq!(text("freenapse\nBattery 50% (charging)"), "freenapse\n电量 50%（充电中）");
        }
        assert_eq!(text("C:\\Users\\Default\\config.toml"), "C:\\Users\\Default\\config.toml");
    }
}

/// This consent text must be complete in both GUI languages.
pub fn unverified_write_warning(model: &str, product_id: u16) -> String {
    if cfg!(feature = "zh-cn") {
        format!(
            "尚无人确认 {model}（产品 ID 0x{product_id:04x}）可安全写入。\n\n继续后，freenapse 会将你修改的设置发送到此鼠标。如果设备错误处理设置，可能需要使用雷云恢复。\n\n是否自行承担风险并允许写入？"
        )
    } else {
        format!(
            "Nobody has confirmed writes on the {model} (product id 0x{product_id:04x}) yet.\n\nIf you continue, freenapse sends the changes you make to this mouse. A setting the mouse takes the wrong way may have to be put back with Razer Synapse.\n\nAllow writes to this mouse, at your own risk?"
        )
    }
}
