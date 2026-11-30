//! The slice application's demo world.
//!
//! Deliberately simple, deterministic game-side policy illustrating the
//! engine/game boundary (P5): this code lives *outside* the reusable
//! engine, in whatever form the game chooses — here, plain code.
//!
//! SLICE-11 (the bound trade, priced and recorded): `log`/`counters`
//! are UNBOUNDED by design. The only unbounded driver is the
//! interactive stdin REPL (a human — or a piped stdin — enqueueing
//! events without end); every in-repo workload (the session battery,
//! the fingerprint selftest) drives a bounded command sequence, and
//! no non-interactive consumer adopts this world. The same session's
//! `Spine` retains its own executed-event history for replay on that
//! same path, so a log ring would not bound the REPL's memory — it
//! would only move the DemoWorld state fingerprint (the cli_corpus
//! pin `state=937bd3b6f56f07e0`) through a versioned domain bump
//! with a folded drop count (the SLICE-05 pattern). The
//! lightweight-source law prices that as speculative structure with
//! no second consumer; REVISIT when a non-interactive workload
//! adopts `DemoWorld`.

use std::collections::BTreeMap;

use engine_core::{Event, EventClass, ExecCtx, Fingerprinter, World};

pub struct DemoWorld {
    /// payload -> executions
    counters: BTreeMap<u64, u64>,
    /// execution log: (seq, executed tick) — see the module doc for
    /// the bound trade.
    log: Vec<(u64, u64)>,
}

impl DemoWorld {
    pub fn new() -> Self {
        DemoWorld {
            counters: BTreeMap::new(),
            log: Vec::new(),
        }
    }

    pub fn counters(&self) -> &BTreeMap<u64, u64> {
        &self.counters
    }

    pub fn log(&self) -> &[(u64, u64)] {
        &self.log
    }

    pub fn total_executions(&self) -> u64 {
        self.log.len() as u64
    }
}

impl Default for DemoWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl World for DemoWorld {
    fn execute(&mut self, event: &Event, ctx: &mut ExecCtx) {
        *self.counters.entry(event.payload).or_insert(0) += 1;
        self.log.push((event.id.seq, ctx.executed_tick().as_u64()));

        // Deterministic demo policy:
        // - payload divisible by 3: execution-relative follow-up after 1..=4 ticks
        // - payload divisible by 5: fixed logical-time event 7 ticks ahead
        // - payload divisible by 7: follow-up chained on the currently
        //   executing event (valid: the spine records execution before the
        //   handler)
        // Payload arithmetic is deliberately checked (independent audit
        // 2026-10-19, item 3): a follow-up whose payload would exceed
        // u64::MAX is not spawned — the chain terminates instead of
        // panicking or wrapping. (Saturating would loop forever: u64::MAX
        // is divisible by both 3 and 5.)
        if event.payload.is_multiple_of(3)
            && let Some(next) = event.payload.checked_add(1)
        {
            ctx.follow_up(1 + event.payload % 4, event.class, next, Vec::new());
        }
        if event.payload.is_multiple_of(5)
            && let Some(next) = event.payload.checked_add(2)
        {
            ctx.schedule_at(
                ctx.executed_tick().saturating_add(7),
                EventClass::new(1),
                next,
                Vec::new(),
            );
        }
        if event.payload.is_multiple_of(7)
            && let Some(next) = event.payload.checked_add(3)
        {
            ctx.follow_up(2, EventClass::new(2), next, vec![event.id]);
        }
    }

    fn fingerprint(&self, fp: &mut Fingerprinter) {
        fp.write_str("engine-slice/demo-world/2");
        fp.write_usize(self.log.len());
        for (seq, tick) in &self.log {
            fp.write_u64(*seq);
            fp.write_u64(*tick);
        }
        fp.write_usize(self.counters.len());
        for (payload, count) in &self.counters {
            fp.write_u64(*payload);
            fp.write_u64(*count);
        }
    }
}
