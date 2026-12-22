// Keep the original display name and strip the last extension only.
pub fn stem(value: &str) -> &str {
    let name = value.rsplit(['/', '\\']).next().unwrap_or_default();
    match name.rsplit_once('.') {
        Some((prefix, _)) if !prefix.is_empty() => prefix,
        _ => name,
    }
}

pub fn safe_name(value: &str) -> Result<&str, &'static str> {
    let head = value.split('.').next().unwrap_or_default();
    let device = ["con", "prn", "aux", "nul"]
        .iter()
        .any(|s| head.eq_ignore_ascii_case(s))
        || (head.len() == 4
            && matches!(head.as_bytes()[3], b'1'..=b'9')
            && (head.as_bytes()[..3].eq_ignore_ascii_case(b"com")
                || head.as_bytes()[..3].eq_ignore_ascii_case(b"lpt")));
    if value.is_empty()
        || value.ends_with([' ', '.'])
        || device
        || value.bytes().any(|b| b < 32 || b"<>:\"/\\|?*".contains(&b))
    {
        return Err("Invalid Windows file name");
    }
    Ok(value)
}
