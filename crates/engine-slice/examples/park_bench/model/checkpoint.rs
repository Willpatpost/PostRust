//! Only canonical game state is written. Rebuild the distance tables
//! and the walker census from the authored topology and guest positions.
use super::*;
use engine_core::{Decoder, SaveError};

const INVALID: SaveError = SaveError::Integrity("boardwalk/state");

impl SaveWorld for Park {
    const SAVE_DOMAIN: &'static str = "bench/boardwalk/1";

    fn save(&self, e: &mut Encoder) {
        for v in [self.tick, self.side, self.edit_every] {
            e.write_u32(v)
        }
        e.write_count(self.dormant.len());
        for &(id, reserve) in &self.dormant {
            e.write_u32(id);
            e.write_u32(reserve);
        }
        for v in self.crew {
            e.write_u32(v);
        }
        let t = &self.totals;
        for v in [
            t.boarded,
            t.completed,
            t.abandoned,
            t.exited,
            t.wages,
            t.cash,
            t.max_wait,
            t.route_reads,
            t.edits,
        ] {
            e.write_u32(v);
        }
        e.write_count(self.guests.len());
        for g in &self.guests {
            e.write_u8(g.pos);
            e.write_u8(g.target);
            e.write_u8(match g.mode {
                Mode::Walking => 0,
                Mode::Waiting => 1,
                Mode::Riding => 2,
                Mode::Gone => 3,
            });
            e.write_u32(u32::from(g.wallet));
            e.write_u32(g.joined);
        }
        for ride in &self.rides {
            e.write_u32(ride.ready);
            e.write_count(ride.queue.len());
            for &id in &ride.queue {
                e.write_u32(id as u32);
            }
            e.write_count(ride.riders.len());
            for &id in &ride.riders {
                e.write_u32(id as u32);
            }
        }
    }
    fn restore(d: &mut Decoder) -> Result<Self, SaveError> {
        let tick = d.read_u32()?;
        let side = d.read_u32()?;
        let edit_every = d.read_u32()?;
        if tick > END || !(1..=4096).contains(&side) || edit_every == 0 {
            return Err(INVALID);
        }
        let count = d.read_count(65536, "boardwalk", "inactive districts")?;
        if count >= u64::from(side * side) {
            return Err(INVALID);
        }
        let mut dormant = Vec::with_capacity(count as usize);
        for ordinal in 1..=count as u32 {
            let id = district_id(side, count as u32, ordinal);
            if d.read_u32()? != id {
                return Err(INVALID);
            }
            dormant.push((id, d.read_u32()?));
        }
        let mut crew = [0; CREW];
        for time in &mut crew {
            *time = d.read_u32()?;
        }
        let totals = Totals {
            boarded: d.read_u32()?,
            completed: d.read_u32()?,
            abandoned: d.read_u32()?,
            exited: d.read_u32()?,
            wages: d.read_u32()?,
            cash: d.read_u32()?,
            max_wait: d.read_u32()?,
            route_reads: d.read_u32()?,
            edits: d.read_u32()?,
        };
        if totals.edits != tick.min(EVACUATE - 1) / edit_every {
            return Err(INVALID);
        }
        let routes = Routes::build(totals.edits % 2 == 1);
        let n = d.read_count(20000, "boardwalk", "guests")? as usize;
        let mut guests = Vec::with_capacity(n);
        let mut crowd = [0; CELLS];
        for _ in 0..n {
            let pos = d.read_u8()?;
            let target = d.read_u8()?;
            let mode = match d.read_u8()? {
                0 => Mode::Walking,
                1 => Mode::Waiting,
                2 => Mode::Riding,
                3 => Mode::Gone,
                _ => return Err(INVALID),
            };
            let wallet = u8::try_from(d.read_u32()?).map_err(|_| INVALID)?;
            let joined = d.read_u32()?;
            if pos as usize >= CELLS
                || usize::from(target) > RIDES
                || wallet > WALLET
                || joined > tick
            {
                return Err(INVALID);
            }
            if mode == Mode::Walking {
                crowd[pos as usize] += 1;
            }
            guests.push(Guest {
                pos,
                target,
                mode,
                wallet,
                joined,
            });
        }
        let mut rides = std::array::from_fn(|_| Ride {
            queue: VecDeque::new(),
            riders: Vec::new(),
            ready: 0,
        });
        let mut seen = vec![false; n];
        for (i, r) in rides.iter_mut().enumerate() {
            r.ready = d.read_u32()?;
            for mode in [Mode::Waiting, Mode::Riding] {
                let capacity = if mode == Mode::Waiting { n } else { seats(n) };
                for _ in 0..d.read_count(capacity as u64, "boardwalk", "passengers")? {
                    let id = d.read_u32()? as usize;
                    let g = guests.get(id).ok_or(INVALID)?;
                    if std::mem::replace(&mut seen[id], true)
                        || usize::from(g.target) != i
                        || g.mode != mode
                        || !Routes::arrived(g.pos, i)
                    {
                        return Err(INVALID);
                    }
                    if mode == Mode::Waiting {
                        r.queue.push_back(id);
                    } else {
                        r.riders.push(id);
                    }
                }
            }
        }
        d.finish()?;
        if guests
            .iter()
            .zip(seen)
            .any(|(g, listed)| listed != matches!(g.mode, Mode::Waiting | Mode::Riding))
        {
            return Err(INVALID);
        }
        Ok(Self {
            tick,
            side,
            edit_every,
            dormant,
            guests,
            rides,
            crew,
            totals,
            routes,
            crowd,
        })
    }
}
