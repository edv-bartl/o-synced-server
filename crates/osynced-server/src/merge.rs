//! Line-based three-way merge with o-synced's fixed rules (see SPEC.md).
//!
//! Never merges below line level. Overlapping edits become an inline conflict callout.

use similar::{Algorithm, DiffTag, capture_diff_slices};

pub const MARK: &str = "> [!conflict]";
pub const MARK_END: &str = "> [!conflict] end";

pub struct Labels {
    /// Who wrote the current server version, e.g. "laptop · 2026-12-21 14:02".
    pub cur: String,
    /// Who uploaded the incoming version.
    pub mine: String,
}

#[derive(Debug, PartialEq)]
pub struct Merged {
    pub text: String,
    pub conflicts: u32,
}

impl Merged {
    fn clean(text: &str) -> Self {
        Merged { text: text.to_string(), conflicts: 0 }
    }
}

/// `base`: common ancestor (empty if the uploader never saw the file),
/// `cur`: current server text, `mine`: uploaded text.
pub fn merge3(base: &str, cur: &str, mine: &str, auto: bool, labels: &Labels) -> Merged {
    if cur == mine || base == mine {
        return Merged::clean(cur);
    }
    if base == cur {
        return Merged::clean(mine);
    }
    if base.trim().is_empty() {
        // Both sides started from nothing: never interleave, just concatenate.
        if cur.trim().is_empty() {
            return Merged::clean(mine);
        }
        if mine.trim().is_empty() {
            return Merged::clean(cur);
        }
        return Merged::clean(&format!("{}\n\n{}", cur.trim_end_matches('\n'), mine.trim_start_matches('\n')));
    }

    // Work on newline-terminated text so the last line can't get glued to an appended one.
    let keep_no_eol = !cur.ends_with('\n') && !mine.ends_with('\n');
    let (base, cur, mine) = (with_eol(base), with_eol(cur), with_eol(mine));
    let b: Vec<&str> = base.split_inclusive('\n').collect();
    let c: Vec<&str> = cur.split_inclusive('\n').collect();
    let m: Vec<&str> = mine.split_inclusive('\n').collect();

    let hc = hunks(&b, &c, Side::Cur);
    let hm = hunks(&b, &m, Side::Mine);

    let clusters = if auto || hc.is_empty() || hm.is_empty() {
        cluster(hc.iter().chain(hm.iter()).cloned().collect())
    } else {
        // No auto-merge: one region spanning every change on both sides.
        let all: Vec<Hunk> = hc.iter().chain(hm.iter()).cloned().collect();
        let lo = all.iter().map(|h| h.s).min().unwrap();
        let hi = all.iter().map(|h| h.e).max().unwrap();
        vec![Cluster { lo, hi, hunks: all }]
    };

    let mut out = String::new();
    let mut conflicts = 0;
    let mut pos = 0;
    for cl in &clusters {
        b[pos..cl.lo].iter().for_each(|l| out.push_str(l));
        let has_cur = cl.hunks.iter().any(|h| h.side == Side::Cur);
        let has_mine = cl.hunks.iter().any(|h| h.side == Side::Mine);
        let ct = side_text(&b, &c, cl, Side::Cur);
        let mt = side_text(&b, &m, cl, Side::Mine);
        match (has_cur, has_mine) {
            (true, false) => out.push_str(&ct),
            (false, true) => out.push_str(&mt),
            _ if ct == mt => out.push_str(&ct),
            _ if inside_callout(&b, cl.lo, cl.hi) => {
                // Already inside an open conflict callout: append a block, never nest.
                conflicts += 1;
                out.push_str(&ct);
                out.push_str(&tag(&labels.mine, &mt));
            }
            _ => {
                conflicts += 1;
                out.push_str(&conflict_block(&ct, &mt, labels));
            }
        }
        pos = cl.hi;
    }
    b[pos..].iter().for_each(|l| out.push_str(l));

    if keep_no_eol && out.ends_with('\n') {
        out.pop();
    }
    Merged { text: out, conflicts }
}

fn with_eol(s: &str) -> String {
    if s.is_empty() || s.ends_with('\n') { s.to_string() } else { format!("{s}\n") }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Side {
    Cur,
    Mine,
}

/// A change on one side: base lines `s..e` are replaced by that side's lines `ns..ne`.
#[derive(Clone, Debug)]
struct Hunk {
    side: Side,
    s: usize,
    e: usize,
    ns: usize,
    ne: usize,
}

struct Cluster {
    lo: usize,
    hi: usize,
    hunks: Vec<Hunk>,
}

fn hunks(base: &[&str], other: &[&str], side: Side) -> Vec<Hunk> {
    let mut out: Vec<Hunk> = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, base, other) {
        let (tag, o, n) = op.as_tag_tuple();
        if tag == DiffTag::Equal {
            continue;
        }
        if let Some(last) = out.last_mut()
            && last.e == o.start
            && last.ne == n.start
        {
            last.e = o.end;
            last.ne = n.end;
            continue;
        }
        out.push(Hunk { side, s: o.start, e: o.end, ns: n.start, ne: n.end });
    }
    out
}

/// Group hunks whose base ranges overlap or touch. Touching counts as overlap:
/// edits on adjacent lines from both sides become a conflict rather than a guess.
fn cluster(mut all: Vec<Hunk>) -> Vec<Cluster> {
    all.sort_by_key(|h| (h.s, h.e));
    let mut out: Vec<Cluster> = Vec::new();
    for h in all {
        if let Some(cl) = out.last_mut()
            && h.s <= cl.hi
        {
            cl.hi = cl.hi.max(h.e);
            cl.hunks.push(h);
            continue;
        }
        out.push(Cluster { lo: h.s, hi: h.e, hunks: vec![h] });
    }
    out
}

/// The text one side has for the cluster's base range.
fn side_text(base: &[&str], lines: &[&str], cl: &Cluster, side: Side) -> String {
    let mut out = String::new();
    let mut pos = cl.lo;
    for h in cl.hunks.iter().filter(|h| h.side == side) {
        base[pos..h.s].iter().for_each(|l| out.push_str(l));
        lines[h.ns..h.ne].iter().for_each(|l| out.push_str(l));
        pos = h.e;
    }
    base[pos..cl.hi].iter().for_each(|l| out.push_str(l));
    out
}

fn tag(label: &str, text: &str) -> String {
    if text.is_empty() { format!("{MARK} {label} · deleted\n") } else { format!("{MARK} {label}\n{text}") }
}

/// Is base range `lo..hi` between a callout header and its end marker?
fn inside_callout(b: &[&str], lo: usize, hi: usize) -> bool {
    if b[lo..hi].iter().any(|l| l.starts_with(MARK)) {
        return false;
    }
    let open = matches!(b[..lo].iter().rev().find(|l| l.starts_with(MARK)), Some(l) if !l.starts_with(MARK_END));
    open && b[hi..].iter().any(|l| l.starts_with(MARK))
}

fn conflict_block(cur: &str, mine: &str, labels: &Labels) -> String {
    // The server side already holds a callout here (made by an earlier merge): add a block to it.
    if !mine.contains(MARK)
        && let Some(idx) = cur.rfind(&format!("{MARK_END}\n")).filter(|&i| i == 0 || cur.as_bytes()[i - 1] == b'\n')
    {
        return format!("{}{}{}", &cur[..idx], tag(&labels.mine, mine), &cur[idx..]);
    }
    format!("{}{}{MARK_END}\n", tag(&labels.cur, cur), tag(&labels.mine, mine))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> Labels {
        Labels { cur: "A".into(), mine: "B".into() }
    }
    fn m(base: &str, cur: &str, mine: &str) -> Merged {
        merge3(base, cur, mine, true, &l())
    }

    #[test]
    fn both_started_empty_concatenates() {
        let r = m("", "Einkauf: Milch\n", "Todo: Server patchen\n");
        assert_eq!(r.text, "Einkauf: Milch\n\nTodo: Server patchen\n");
        assert_eq!(r.conflicts, 0);
    }

    #[test]
    fn whitespace_only_base_counts_as_empty() {
        let r = m("\n", "a\nb\n", "x\ny\n");
        assert_eq!(r.text, "a\nb\n\nx\ny\n");
    }

    #[test]
    fn fast_paths() {
        assert_eq!(m("a\n", "a\n", "b\n").text, "b\n");
        assert_eq!(m("a\n", "b\n", "a\n").text, "b\n");
        assert_eq!(m("a\n", "b\n", "b\n").text, "b\n");
    }

    #[test]
    fn different_lines_merge_cleanly() {
        let base = "1\n2\n3\n4\n5\n";
        let r = m(base, "1 cur\n2\n3\n4\n5\n", "1\n2\n3\n4\n5 mine\n");
        assert_eq!(r.text, "1 cur\n2\n3\n4\n5 mine\n");
        assert_eq!(r.conflicts, 0);
    }

    #[test]
    fn same_line_becomes_callout_never_interleaved() {
        let base = "a\nServer down\nz\n";
        let r = m(base, "a\nServer ist seit Montag down\nz\n", "a\nServer läuft wieder\nz\n");
        assert_eq!(
            r.text,
            "a\n> [!conflict] A\nServer ist seit Montag down\n> [!conflict] B\nServer läuft wieder\n> [!conflict] end\nz\n"
        );
        assert_eq!(r.conflicts, 1);
    }

    #[test]
    fn identical_change_on_both_sides_is_not_a_conflict() {
        let r = m("a\nb\nc\n", "a\nX\nc\nd\n", "a\nX\nc\n");
        assert_eq!(r.text, "a\nX\nc\nd\n");
        assert_eq!(r.conflicts, 0);
    }

    #[test]
    fn both_append_at_end_is_a_conflict_with_both_kept() {
        let r = m("a\n", "a\ncur\n", "a\nmine\n");
        assert!(r.text.contains("cur\n") && r.text.contains("mine\n"));
        assert_eq!(r.conflicts, 1);
    }

    #[test]
    fn missing_final_newline_does_not_glue_lines() {
        let r = m("a\nb", "a changed\nb", "a\nb\nc");
        assert_eq!(r.text, "a changed\nb\nc");
    }

    #[test]
    fn delete_vs_edit_shows_deleted_label() {
        let r = m("a\nb\nc\n", "a\nc\n", "a\nB!\nc\n");
        assert!(r.text.contains("> [!conflict] A · deleted\n> [!conflict] B\nB!\n> [!conflict] end\n"));
    }

    #[test]
    fn conflict_in_open_callout_adds_block_instead_of_nesting() {
        let base = "x\n> [!conflict] A\none\n> [!conflict] B\ntwo\n> [!conflict] end\ny\n";
        // cur (server) changed a line inside the callout, mine too.
        let cur = "x\n> [!conflict] A\none!\n> [!conflict] B\ntwo\n> [!conflict] end\ny\n";
        let mine = "x\n> [!conflict] A\none?\n> [!conflict] B\ntwo\n> [!conflict] end\ny\n";
        let r = merge3(base, cur, mine, true, &Labels { cur: "C".into(), mine: "D".into() });
        assert_eq!(r.text.matches(MARK_END).count(), 1, "{}", r.text);
        assert_eq!(r.conflicts, 1);
    }

    #[test]
    fn merging_result_again_is_stable() {
        // Re-uploading the merged result on top of itself must be a no-op (no loops).
        let base = "1\n2\n3\n";
        let r = m(base, "1\n2 a\n3\n", "1\n2 b\n3\n");
        let again = m(&r.text, &r.text, &r.text);
        assert_eq!(again.text, r.text);
    }

    #[test]
    fn no_auto_merge_puts_everything_in_one_callout() {
        let base = "1\n2\n3\n4\n5\n";
        let r = merge3(base, "1 c\n2\n3\n4\n5\n", "1\n2\n3\n4\n5 m\n", false, &l());
        assert_eq!(r.conflicts, 1);
        assert!(r.text.starts_with("> [!conflict] A\n1 c\n2\n3\n4\n5\n> [!conflict] B\n1\n2\n3\n4\n5 m\n"));
    }
}
