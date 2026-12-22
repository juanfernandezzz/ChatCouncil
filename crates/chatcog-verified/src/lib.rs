//! The part of ChatCOG that is proved, not just tested: `cargo verus verify` checks it in CI. It also builds with a
//! plain `cargo build`, so the code that is proved is the code that ships.

use vstd::prelude::*;

verus! {

/// "=== "
pub open spec fn open() -> Seq<u8> {
    seq![61u8, 61u8, 61u8, 32u8]
}

/// " ===\n"
pub open spec fn close() -> Seq<u8> {
    seq![32u8, 61u8, 61u8, 61u8, 10u8]
}

/// The blank line between one answer and the next; nothing before the first.
pub open spec fn gap(k: int) -> Seq<u8> {
    if k == 0 {
        Seq::empty()
    } else {
        seq![10u8, 10u8]
    }
}

/// The first `n` answers joined, in order: `=== label ===`, a line break and the answer.
pub open spec fn joined(parts: Seq<(&[u8], &[u8])>, n: nat) -> Seq<u8>
    decreases n,
{
    if n == 0 {
        Seq::empty()
    } else {
        joined(parts, (n - 1) as nat) + gap(n - 1) + open() + parts[n - 1].0@ + close() + parts[n - 1].1@
    }
}

/// Where answer `k` starts in the joined text.
pub open spec fn start(parts: Seq<(&[u8], &[u8])>, k: int) -> int {
    (joined(parts, k as nat).len() + gap(k).len() + open().len() + parts[k].0@.len() + close().len()) as int
}

/// Joins the answers, each one a (label, answer) pair, into one text. Proved: the text is exactly the labelled
/// answers in the given order; every answer is there whole, and each one ends before the next one starts.
pub fn join(parts: &[(&[u8], &[u8])]) -> (out: Vec<u8>)
    ensures
        out@ == joined(parts@, parts@.len()),
        forall|k: int|
            #![trigger start(parts@, k)]
            0 <= k < parts@.len() ==> 0 <= start(parts@, k) && start(parts@, k) + parts@[k].1@.len() <= out@.len()
                && out@.subrange(start(parts@, k), start(parts@, k) + parts@[k].1@.len()) == parts@[k].1@,
        forall|k: int|
            #![trigger start(parts@, k)]
            0 <= k < parts@.len() - 1 ==> start(parts@, k) + parts@[k].1@.len() < start(parts@, k + 1),
{
    let mut out: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while i < parts.len()
        invariant
            i <= parts@.len(),
            out@ == joined(parts@, i as nat),
        decreases parts@.len() - i,
    {
        let ghost before = out@;
        if i > 0 {
            out.push(b'\n');
            out.push(b'\n');
        }
        out.push(b'=');
        out.push(b'=');
        out.push(b'=');
        out.push(b' ');
        out.extend_from_slice(parts[i].0);
        out.push(b' ');
        out.push(b'=');
        out.push(b'=');
        out.push(b'=');
        out.push(b'\n');
        out.extend_from_slice(parts[i].1);
        proof {
            assert(out@ =~= before + gap(i as int) + open() + parts@[i as int].0@ + close() + parts@[i as int].1@);
        }
        i += 1;
    }
    proof {
        assert forall|k: int| #![trigger start(parts@, k)] 0 <= k < parts@.len() implies 0 <= start(parts@, k)
            && start(parts@, k) + parts@[k].1@.len() <= out@.len() && out@.subrange(
            start(parts@, k),
            start(parts@, k) + parts@[k].1@.len(),
        ) == parts@[k].1@ by {
            prefix(parts@, k + 1, parts@.len() as int);
            let upto = joined(parts@, (k + 1) as nat);
            let (a, b) = (start(parts@, k), start(parts@, k) + parts@[k].1@.len());
            assert(upto.len() == b);
            assert(upto.subrange(a, b) =~= parts@[k].1@);
            assert(out@.subrange(a, b) =~= out@.subrange(0, b).subrange(a, b));
        }
    }
    out
}

/// What is already joined does not change when more answers are added.
proof fn prefix(parts: Seq<(&[u8], &[u8])>, m: int, n: int)
    requires
        0 <= m <= n <= parts.len(),
    ensures
        joined(parts, m as nat).len() <= joined(parts, n as nat).len(),
        joined(parts, n as nat).subrange(0, joined(parts, m as nat).len() as int) == joined(parts, m as nat),
    decreases n - m,
{
    if m < n {
        prefix(parts, m, n - 1);
        assert(joined(parts, n as nat).subrange(0, joined(parts, m as nat).len() as int) =~= joined(
            parts,
            (n - 1) as nat,
        ).subrange(0, joined(parts, m as nat).len() as int));
    } else {
        assert(joined(parts, n as nat).subrange(0, joined(parts, m as nat).len() as int) =~= joined(parts, m as nat));
    }
}

} // verus!

#[cfg(test)]
mod tests {
    use super::join;

    #[test]
    fn joins_in_order_with_a_blank_line_between() {
        let parts: &[(&[u8], &[u8])] = &[(b"P1", b"one"), (b"P2", b""), (b"P3", b"three\n")];
        assert_eq!(
            join(parts),
            b"=== P1 ===\none\n\n=== P2 ===\n\n\n=== P3 ===\nthree\n"
        );
        assert!(join(&[]).is_empty());
    }
}
