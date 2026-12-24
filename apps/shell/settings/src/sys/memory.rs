//! Settings › Memory: RAM, swap, and virtual memory as Windows programs see
//! it. Wine has no page file of its own: a Windows program sees RAM + Linux's
//! swap as RAM + page file, so this page's "page file" is the system's swap,
//! with Windows' three choices: automatic (compressed RAM, zram), a custom
//! size (a swap file on disk as well) or none. For the whole computer: the
//! admin password, then a rebuild (entropy.json `swap`: "auto", "none" or a
//! size in GB; nix/modules/system-settings.nix).

use super::{Act, Confirm, Key, out, system_setting};
use crate::pages::{Field, Row};

const GB: u64 = 1 << 30;
/// Sizes offered for a swap file on disk, in GB.
pub const SIZES: &[u32] = &[1, 2, 4, 8, 12, 16, 24, 32, 48, 64];
/// Disk space left free whatever size is chosen.
const KEEP_FREE: u64 = 10 * GB;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Swap {
    Auto,
    None,
    /// A swap file on disk of this many GB, plus compressed RAM.
    Size(u32),
}

impl Swap {
    pub fn parse(s: Option<&str>) -> Swap {
        match s.map(str::trim) {
            Some("none") => Swap::None,
            Some(n) if n.parse::<u32>().is_ok_and(|n| n > 0) => Swap::Size(n.parse().unwrap()),
            _ => Swap::Auto,
        }
    }
    /// The value `entropy-system set swap` takes (JSON).
    pub fn json(self) -> String {
        match self {
            Swap::Auto => "\"auto\"".into(),
            Swap::None => "\"none\"".into(),
            Swap::Size(n) => n.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub ram: u64,
    /// Compressed-RAM swap (zram).
    pub zram: u64,
    /// Swap on disk (files and partitions).
    pub disk: u64,
    pub setting: Option<Swap>,
    /// Free space where the swap file goes.
    pub free: u64,
    /// The size picked with ←→ and not applied yet (kept between readings).
    pub draft: Option<u32>,
}

impl State {
    pub fn setting(&self) -> Swap {
        self.setting.unwrap_or(Swap::Auto)
    }
    /// The biggest swap file the disk has room for (counting the current one).
    pub fn max(&self) -> u32 {
        let room = (self.free + self.disk).saturating_sub(KEEP_FREE) / GB;
        SIZES
            .iter()
            .copied()
            .filter(|s| u64::from(*s) <= room)
            .max()
            .unwrap_or(0)
    }
    pub fn size(&self) -> u32 {
        let want = self.draft.unwrap_or(match self.setting() {
            Swap::Size(n) => n,
            _ => 16,
        });
        want.min(self.max()).max(SIZES[0].min(self.max()))
    }
}

/// /proc/meminfo values, in bytes.
pub fn meminfo(text: &str, key: &str) -> u64 {
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        .map_or(0, |kb| kb * 1024)
}

/// /proc/swaps: (compressed RAM, on disk), in bytes.
pub fn swaps(text: &str) -> (u64, u64) {
    let (mut zram, mut disk) = (0, 0);
    for l in text.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 3 {
            continue;
        }
        let size = f[2].parse::<u64>().unwrap_or(0) * 1024;
        if f[0].contains("zram") {
            zram += size;
        } else {
            disk += size;
        }
    }
    (zram, disk)
}

pub fn probe() -> State {
    let mem = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let (zram, disk) = swaps(&std::fs::read_to_string("/proc/swaps").unwrap_or_default());
    let free = out("df", &["-B1", "--output=avail", "/var/lib"])
        .and_then(|o| o.lines().nth(1)?.trim().parse().ok())
        .unwrap_or(0);
    State {
        ram: meminfo(&mem, "MemTotal"),
        zram,
        disk,
        setting: Some(Swap::parse(system_setting("swap").as_deref())),
        free,
        draft: None,
    }
}

fn gb(b: u64) -> String {
    format!("{:.1} GB", b as f64 / GB as f64)
}

pub fn rows(st: &Option<State>) -> Vec<Row> {
    let mut rows = vec![Row::Blank];
    let Some(st) = st else {
        return rows;
    };
    rows.push(Row::Head("MEMORY".into(), String::new()));
    rows.push(Row::Blank);
    rows.push(Row::Info("RAM".into(), gb(st.ram)));
    let mut swap = format!("{}  compressed RAM", gb(st.zram));
    if st.disk > 0 {
        swap += &format!(" + {} on disk", gb(st.disk));
    }
    if st.zram + st.disk == 0 {
        swap = "none".into();
    }
    rows.push(Row::Info("Swap now".into(), swap));
    rows.push(Row::Info(
        "Windows sees".into(),
        format!("{}  RAM + page file", gb(st.ram + st.zram + st.disk)),
    ));
    rows.push(Row::Blank);
    rows.push(Row::Head(
        "VIRTUAL MEMORY (PAGE FILE)".into(),
        "Enter choose · ←→ size · for everyone: admin password".into(),
    ));
    rows.push(Row::Blank);
    let set = st.setting();
    let radio = |on: bool| if on { "(•)" } else { "( )" }.to_string();
    rows.push(Row::Item {
        glyph: radio(set == Swap::Auto),
        name: "Automatic".into(),
        kind: String::new(),
        note: format!("compressed RAM, half the memory ({})", gb(st.ram / 2)),
        field: Field::Sys("auto".into()),
    });
    let max = st.max();
    rows.push(Row::Item {
        glyph: radio(matches!(set, Swap::Size(_))),
        name: "Custom size".into(),
        kind: if max > 0 {
            format!("‹ {} GB ›", st.size())
        } else {
            String::new()
        },
        note: "on disk, plus compressed RAM".into(),
        field: Field::Sys("custom".into()),
    });
    rows.push(Row::Note(if max > 0 {
        format!("{} free on the disk · up to {max} GB", gb(st.free))
    } else {
        "Not enough free disk space for a swap file.".into()
    }));
    rows.push(Row::Item {
        glyph: radio(set == Swap::None),
        name: "None".into(),
        kind: String::new(),
        note: "some installers and games fail".into(),
        field: Field::Sys("none".into()),
    });
    rows.push(Row::Blank);
    rows.push(Row::Note(
        "Big installers (repacks) and some games need more: try Custom, 16–32 GB.".into(),
    ));
    rows.push(Row::Note(
        "Windows programs (Wine, Proton) see RAM + swap as RAM + page file.".into(),
    ));
    rows
}

fn apply(want: Swap, current: Swap) -> Act {
    if want == current {
        return Act::None;
    }
    let what = match want {
        Swap::Auto => "  Virtual memory: automatic (compressed RAM).".to_string(),
        Swap::None => "  Virtual memory: none. Some installers and games will fail.".into(),
        Swap::Size(n) => format!("  Virtual memory: a {n} GB swap file on disk, plus compressed RAM."),
    };
    Act::Confirm(Confirm::new(
        " Virtual memory ",
        &[
            &what,
            "  For everyone on this computer. Asks for the admin password,",
            "  then rebuilds the system (a minute or two). No restart needed.",
        ],
        vec![
            (
                "Apply",
                Act::admin("Changing virtual memory", &["set", "swap", &want.json()], None),
            ),
            ("Cancel", Act::None),
        ],
    ))
}

pub fn key(st: &mut Option<State>, field: &str, k: Key) -> Act {
    let Some(st) = st else { return Act::None };
    let current = st.setting();
    match (field, k) {
        ("auto", Key::Enter) => apply(Swap::Auto, current),
        ("none", Key::Enter) => apply(Swap::None, current),
        ("custom", Key::Left | Key::Right) if st.max() > 0 => {
            let cur = st.size();
            let i = SIZES.iter().position(|s| *s >= cur).unwrap_or(0) as i32;
            let n = (i + if k == Key::Left { -1 } else { 1 }).clamp(0, SIZES.len() as i32 - 1);
            st.draft = Some(SIZES[n as usize].min(st.max()));
            Act::None
        }
        ("custom", Key::Enter) if st.max() > 0 => apply(Swap::Size(st.size()), current),
        ("custom", Key::Enter) => Act::Msg("There isn't enough free disk space for a swap file.".into()),
        _ => Act::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_memory_and_swap() {
        let mem = "MemTotal:       16261020 kB\nMemFree:         1000 kB\n";
        assert_eq!(meminfo(mem, "MemTotal"), 16261020 * 1024);
        let sw = "Filename\tType\tSize\tUsed\tPriority\n/dev/zram0 partition 8130508 0 5\n/var/lib/swapfile file 16777212 0 -2\n";
        assert_eq!(swaps(sw), (8130508 * 1024, 16777212 * 1024));
        assert_eq!(Swap::parse(Some("auto")), Swap::Auto);
        assert_eq!(Swap::parse(Some("none")), Swap::None);
        assert_eq!(Swap::parse(Some("16")), Swap::Size(16));
        assert_eq!(Swap::parse(None), Swap::Auto);
        assert_eq!(Swap::Size(16).json(), "16");
        assert_eq!(Swap::None.json(), "\"none\"");
    }

    #[test]
    fn sizes_fit_the_disk() {
        let mut st = State {
            free: 40 * GB,
            ..Default::default()
        };
        assert_eq!(st.max(), 24);
        assert_eq!(st.size(), 16);
        let mut o = Some(st.clone());
        key(&mut o, "custom", Key::Right);
        assert_eq!(o.as_ref().unwrap().size(), 24);
        key(&mut o, "custom", Key::Right);
        assert_eq!(o.as_ref().unwrap().size(), 24);
        st.free = 5 * GB;
        assert_eq!(st.max(), 0);
        // The current swap file's space counts as room.
        st.disk = 16 * GB;
        assert_eq!(st.max(), 8);
    }
}
