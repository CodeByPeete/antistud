/// The file that a Windows shortcut (`.lnk`) stands for, or nothing if it doesn't say so in Unicode.
pub fn shortcut_target(shortcut: &[u8]) -> Option<String> {
    let number = |at: usize, count: usize| -> Option<usize> {
        let bytes = shortcut.get(at..at.checked_add(count)?)?;
        Some(bytes.iter().rev().fold(0, |sum, byte| sum << 8 | usize::from(*byte)))
    };
    let head = number(0, 4).filter(|head| *head == 0x4C)?;
    let flags = number(20, 4)?;
    let has = |bit: u32| flags >> bit & 1 == 1;
    if !has(7) {
        return None;
    }
    let mut at = head;
    if has(0) {
        at += 2 + number(at, 2)?;
    }
    if has(1) {
        at += number(at, 4)?;
    }
    let mut text = || {
        let count = number(at, 2)?;
        let units: Vec<u16> =
            (0..count).map(|unit| Some(number(at + 2 + 2 * unit, 2)? as u16)).collect::<Option<_>>()?;
        at += 2 + 2 * count;
        String::from_utf16(&units).ok()
    };
    if has(2) {
        text()?;
    }
    let path = if has(3) { text()? } else { return None };
    let path = path.strip_prefix(".\\").unwrap_or(&path);
    // Without a folder to start from, the path is seen from the shortcut itself.
    Some(match has(4).then(&mut text).flatten() {
        Some(folder) => format!("{}\\{path}", folder.trim_end_matches('\\')),
        None => path.to_owned(),
    })
}
