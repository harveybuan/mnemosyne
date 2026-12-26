//! Where every star is: its parent, and how it circles it. Pure and deterministic.
//! A star's place at time t is a short formula along its parents; the page works it
//! out. What is once given is remembered in `Slots`, so that nothing ever jumps.
use crate::sky::{Graph, Kind, NONE};
use std::collections::{BTreeMap, HashMap};
use std::f32::consts::TAU;

/// hash of id → four numbers. No names, no text.
pub type Slots = HashMap<u64, [f32; 4]>;

const GOLDEN: f32 = 2.399_963;
/// Where the arms begin, and how fast a disc grows with its places.
pub const CORE: f32 = 16.0;
const SPREAD: f32 = 8.5;
/// Room an arm item takes beyond its memories.
const ROOM: f32 = 2.5;
/// How tightly the arms wind.
pub const TWIST: f32 = 2.6;
/// Fewer memories than this make a small star system, without arms.
const ARMS_FROM: usize = 14;
const ARM: f32 = 0.0;
const ORBIT: f32 = 1.0;

/// For a star with no parent, `radius`, `angle` and `height` are x, y and z.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Orbit {
    pub parent: u32,
    pub radius: f32,
    pub angle: f32,
    pub height: f32,
    /// Radians a second.
    pub speed: f32,
    pub tilt: f32,
    /// The direction of the axis the orbit is tilted about.
    pub lean: f32,
}

/// What the page needs to draw a galaxy's dust and to frame it.
#[derive(Clone, Debug)]
pub struct Galaxy {
    pub core: u32,
    pub radius: f32,
    pub arms: u32,
    pub speed: f32,
    pub tilt: f32,
    pub lean: f32,
}

#[derive(Clone, Default)]
pub struct Layout {
    pub orbits: Vec<Orbit>,
    pub galaxies: Vec<Galaxy>,
}

/// FNV-1a: must read the same in every run.
pub fn key(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// A number in 0..1 that belongs to this star; `salt` gives further ones.
fn chance(hash: u64, salt: u64) -> f32 {
    let mut x = hash ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// A parent's mark, small enough to be kept exactly in an f32.
fn mark(hash: u64) -> f32 {
    (hash >> 40) as f32
}

/// The turning and leaning of one disc, from its name alone.
struct Disc {
    speed: f32,
    tilt: f32,
    lean: f32,
}

fn disc(hash: u64) -> Disc {
    let direction = if chance(hash, 1) < 0.5 { -1.0 } else { 1.0 };
    Disc {
        speed: direction * TAU / (260.0 + 220.0 * chance(hash, 2)),
        tilt: 0.06 + 0.3 * chance(hash, 3),
        lean: TAU * chance(hash, 4),
    }
}

/// `filled` is how much of the disc is taken: the radius grows with the root of the memories.
fn disc_radius(filled: f32) -> f32 {
    CORE + SPREAD * filled.sqrt() + 10.0
}

/// The `k`-th place of a disc, `filled` from the core: outward with time.
fn arm_place(k: u32, filled: f32, arms: u32, direction: f32, hash: u64) -> (f32, f32, f32) {
    let r = CORE + SPREAD * filled.sqrt();
    let loose = chance(hash, 5) - 0.5;
    let (angle, r) = if arms == 0 {
        (k as f32 * GOLDEN, r)
    } else {
        let arm = (k % arms) as f32 * TAU / arms as f32;
        // Arms trail behind the turning.
        (arm - direction * TWIST * (r / CORE).ln() + loose * 0.32, r + (chance(hash, 6) - 0.5) * 9.0)
    };
    let height = (chance(hash, 7) - 0.5) * (2.0 + 9.0 * (-r / 60.0).exp());
    (angle, r, height)
}

/// The `k`-th memory of a session: the later, the wider and slower.
fn session_orbit(parent: u32, k: u32, hash: u64, d: &Disc) -> Orbit {
    let radius = 5.0 + 2.3 * (k as f32 + 0.5).sqrt() + chance(hash, 8) * 2.0;
    let turn = 40.0 + 80.0 * (k as f32 / 40.0).min(1.0);
    Orbit {
        parent,
        radius,
        angle: k as f32 * GOLDEN,
        height: 0.0,
        speed: d.speed.signum() * TAU / turn,
        // A few memories swarm; hundreds flatten into a small disc instead of a ball.
        tilt: d.tilt + (chance(hash, 9) - 0.5) * (0.9 / (1.0 + k as f32 / 60.0)),
        lean: d.lean,
    }
}

/// Distance in the plane and above it, as a galaxy's neighbour.
fn clear(taken: &[([f32; 3], f32)], at: [f32; 3], radius: f32) -> bool {
    taken.iter().all(|(c, r)| {
        let (dx, dy, dz) = (at[0] - c[0], at[1] - c[1], at[2] - c[2]);
        (dx * dx + dy * dy + dz * dz).sqrt() >= r + radius + 90.0
    })
}

/// The free spot that keeps the sky a wide, flattened ball, and near its relative if
/// it has one.
fn free_spot(taken: &[([f32; 3], f32)], near: Option<[f32; 3]>, radius: f32, hash: u64) -> [f32; 3] {
    if taken.is_empty() {
        return [0.0; 3];
    }
    let turn = TAU * chance(hash, 10);
    let cost = |at: [f32; 3]| {
        // Seen from above at 35°, a plan about as deep as wide fills a wide window
        // and stays so while it turns.
        let round = (at[0] / 1.1).hypot(at[2]).hypot(at[1] / 0.35);
        round + near.map_or(0.0, |n| 0.3 * (at[0] - n[0]).hypot(at[1] - n[1]).hypot(at[2] - n[2]))
    };
    let spot = |k: u32| {
        let d = 12.0 * (k as f32).sqrt() + radius;
        let a = k as f32 * GOLDEN + turn;
        let lift = (chance(hash.wrapping_add(u64::from(k)), 11) - 0.5) * 0.24;
        [d * a.cos(), d * lift, d * a.sin()]
    };
    // Widen the search until something is free.
    [6_000, 60_000]
        .iter()
        .find_map(|&most| {
            (0..most).map(spot).filter(|&at| clear(taken, at, radius)).min_by(|&a, &b| cost(a).total_cmp(&cost(b)))
        })
        .unwrap_or([0.0; 3])
}

struct Members {
    core: u32,
    list: Vec<u32>,
}

/// Lays the sky out. Stars found in `slots` keep their values; the rest are added.
pub fn sky(g: &Graph, slots: &mut Slots) -> Layout {
    let n = g.nodes.len();
    let hash: Vec<u64> = g.nodes.iter().map(|s| key(&s.id)).collect();
    let mut near: Vec<Vec<u32>> = vec![Vec::new(); n];
    for &(a, b) in &g.links {
        near[a as usize].push(b);
        near[b as usize].push(a);
    }
    let mut galaxies: BTreeMap<u32, Members> = g
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind == Kind::Project)
        .map(|(i, _)| (i as u32, Members { core: i as u32, list: Vec::new() }))
        .collect();
    for (i, s) in g.nodes.iter().enumerate() {
        if s.kind != Kind::Project && s.home != NONE {
            if let Some(m) = galaxies.get_mut(&s.home) {
                m.list.push(i as u32);
            }
        }
    }

    // The next free place and how far the disc is filled, per parent; places of stars
    // that are gone stay taken.
    let mut next: HashMap<(u32, u32), (u32, f32)> = HashMap::new();
    for [k, placed, parent, filled] in slots.values().copied() {
        if placed == ARM || placed == ORBIT {
            let slot = next.entry((placed as u32, parent as u32)).or_default();
            *slot = (slot.0.max(k as u32 + 1), slot.1.max(filled));
        }
    }
    let mut take = |placed: f32, parent: f32, room: f32| {
        let slot = next.entry((placed as u32, parent as u32)).or_default();
        *slot = (slot.0 + 1, slot.1 + room);
        [(slot.0 - 1) as f32, placed, parent, slot.1]
    };

    // Which session each memory belongs to.
    let session_of: Vec<Option<u32>> = (0..n)
        .map(|i| {
            g.nodes[i].kind.is_memory().then(|| near[i].iter().copied().find(|&j| g.nodes[j as usize].kind == Kind::Session))?
        })
        .collect();
    let taken_as = |slots: &Slots, i: usize, placed: f32, parent: f32| {
        slots.get(&hash[i]).is_some_and(|s| s[1] == placed && s[2] == parent)
    };
    for galaxy in galaxies.values() {
        let parent = mark(hash[galaxy.core as usize]);
        let mut order: Vec<u32> = galaxy
            .list
            .iter()
            .copied()
            .filter(|&i| {
                let s = &g.nodes[i as usize];
                s.kind == Kind::Session || (s.kind.is_memory() && session_of[i as usize].is_none())
            })
            .collect();
        order.sort_by(|&a, &b| {
            let (x, y) = (&g.nodes[a as usize], &g.nodes[b as usize]);
            x.at.cmp(&y.at).then_with(|| x.id.cmp(&y.id))
        });
        // A new session's time is that of its first memory, not of its latest.
        for &i in &order {
            if g.nodes[i as usize].kind == Kind::Session && !taken_as(slots, i as usize, ARM, parent) {
                // It takes over the place of the memory that stood alone until now.
                let earlier = near[i as usize]
                    .iter()
                    .find(|&&m| g.nodes[m as usize].kind.is_memory() && taken_as(slots, m as usize, ARM, parent))
                    .and_then(|&m| slots.remove(&hash[m as usize]));
                if let Some(old) = earlier {
                    slots.insert(hash[i as usize], old);
                }
            }
        }
        for i in order {
            if !taken_as(slots, i as usize, ARM, parent) {
                let s = &g.nodes[i as usize];
                let memories = if s.kind == Kind::Session { s.weight } else { 1.0 };
                slots.insert(hash[i as usize], take(ARM, parent, memories + ROOM));
            }
        }
    }
    for i in 0..n {
        if let Some(session) = session_of[i] {
            let parent = mark(hash[session as usize]);
            if !taken_as(slots, i, ORBIT, parent) {
                slots.insert(hash[i], take(ORBIT, parent, 0.0));
            }
        }
    }

    place_galaxies(g, &near, &hash, &galaxies, &next, slots);

    let mut orbits = vec![Orbit { parent: NONE, ..Orbit::default() }; n];
    let mut out = Vec::new();
    for galaxy in galaxies.values() {
        let core = galaxy.core as usize;
        let [x, y, z, arms] = slots[&hash[core]];
        let parent = mark(hash[core]);
        let filled = next.get(&(ARM as u32, parent as u32)).map_or(0.0, |s| s.1);
        let radius = disc_radius(filled);
        let d = disc(hash[core]);
        orbits[core] = Orbit { parent: NONE, radius: x, angle: y, height: z, ..Orbit::default() };
        out.push(Galaxy { core: galaxy.core, radius, arms: arms as u32, speed: d.speed, tilt: d.tilt, lean: d.lean });
        let in_disc = |radius: f32, angle: f32, height: f32, speed: f32| Orbit {
            parent: galaxy.core,
            radius,
            angle,
            height,
            speed,
            tilt: d.tilt,
            lean: d.lean,
        };
        let groups = galaxy.list.iter().filter(|&&i| g.nodes[i as usize].kind == Kind::Group).count().max(1);
        let (mut group, mut task) = (0, 0);
        for &i in &galaxy.list {
            let i = i as usize;
            let h = hash[i];
            match g.nodes[i].kind {
                Kind::Group => {
                    // The ring keeps the size it had when the group was first seen.
                    let ring = *slots.entry(h).or_insert([
                        radius * 1.14 + 10.0 + 20.0 * chance(h, 12),
                        -1.0,
                        TAU * (group as f32 + 0.8 * (chance(h, 26) - 0.5)) / groups as f32,
                        (chance(h, 13) - 0.5) * 8.0,
                    ]);
                    orbits[i] = in_disc(ring[0], ring[2], ring[3], d.speed * 0.6);
                    group += 1;
                }
                Kind::TaskOpen | Kind::TaskWork | Kind::TaskWait | Kind::TaskDone => {
                    let belt = *slots.entry(h).or_insert([CORE * 0.8, -1.0, task as f32 * 0.42, 0.0]);
                    orbits[i] = in_disc(belt[0], belt[2], 1.5, d.speed * 2.0);
                    task += 1;
                }
                Kind::Session | Kind::Memory | Kind::Decision | Kind::Lesson | Kind::Pattern | Kind::Preference
                | Kind::Action | Kind::Summary
                    if session_of[i].is_none() =>
                {
                    let [k, .., filled] = slots[&h];
                    let (angle, r, height) = arm_place(k as u32, filled, arms as u32, d.speed.signum(), h);
                    orbits[i] = in_disc(r, angle, height, d.speed);
                }
                _ => {}
            }
        }
    }
    for i in 0..n {
        if let Some(session) = session_of[i] {
            let home = g.nodes[session as usize].home;
            if home != NONE {
                orbits[i] = session_orbit(session, slots[&hash[i]][0] as u32, hash[i], &disc(hash[home as usize]));
            }
        }
    }
    place_topics(g, &near, &hash, &mut orbits, slots);
    Layout { orbits, galaxies: out }
}

fn place_galaxies(
    g: &Graph,
    near: &[Vec<u32>],
    hash: &[u64],
    galaxies: &BTreeMap<u32, Members>,
    next: &HashMap<(u32, u32), (u32, f32)>,
    slots: &mut Slots,
) {
    let size = |core: u32| disc_radius(next.get(&(ARM as u32, mark(hash[core as usize]) as u32)).map_or(0.0, |s| s.1));
    // How many topics two projects have in common.
    let mut shared: HashMap<(u32, u32), u32> = HashMap::new();
    for (i, _) in g.nodes.iter().enumerate().filter(|(_, s)| s.kind == Kind::Topic) {
        let mut homes: Vec<u32> = near[i].iter().map(|&j| g.nodes[j as usize].home).filter(|&h| h != NONE).collect();
        homes.sort_unstable();
        homes.dedup();
        if homes.len() < 6 {
            for &a in &homes {
                for &b in homes.iter().filter(|&&b| b != a) {
                    *shared.entry((a, b)).or_default() += 1;
                }
            }
        }
    }
    let mut taken: Vec<([f32; 3], f32)> = Vec::new();
    let mut placed: HashMap<u32, [f32; 3]> = HashMap::new();
    let mut waiting = Vec::new();
    for &core in galaxies.keys() {
        match slots.get(&hash[core as usize]) {
            Some(&[x, y, z, _]) => {
                placed.insert(core, [x, y, z]);
                // Room to grow into.
                taken.push(([x, y, z], size(core) * 1.12));
            }
            None => waiting.push(core),
        }
    }
    let memories = |core: u32| galaxies[&core].list.iter().filter(|&&i| g.nodes[i as usize].kind.is_memory()).count();
    waiting.sort_by_key(|&c| (std::cmp::Reverse(memories(c)), g.nodes[c as usize].id.clone()));
    for core in waiting {
        let h = hash[core as usize];
        let relative = placed
            .keys()
            .filter_map(|&other| Some((*shared.get(&(core, other))?, std::cmp::Reverse(other))))
            .max()
            .map(|(_, std::cmp::Reverse(other))| placed[&other]);
        let radius = size(core) * 1.12;
        let at = free_spot(&taken, relative, radius, h);
        taken.push((at, radius));
        placed.insert(core, at);
        let arms = if memories(core) < ARMS_FROM { 0.0 } else { (2 + (h >> 17) % 3) as f32 };
        slots.insert(h, [at[0], at[1], at[2], arms]);
    }
}

/// A topic of one project floats above or below its disc, near its memories. One that
/// several projects share stands still between them.
fn place_topics(g: &Graph, near: &[Vec<u32>], hash: &[u64], orbits: &mut [Orbit], slots: &mut Slots) {
    for i in 0..g.nodes.len() {
        if g.nodes[i].kind != Kind::Topic {
            continue;
        }
        let h = hash[i];
        let memories: Vec<usize> =
            near[i].iter().map(|&j| j as usize).filter(|&j| g.nodes[j].kind.is_memory() && g.nodes[j].home != NONE).collect();
        let mut homes: Vec<u32> = memories.iter().map(|&j| g.nodes[j].home).collect();
        homes.sort_unstable();
        homes.dedup();
        let home = g.nodes[i].home;
        // Numbers: radius or x, angle or y, height or z, and 1 for a bridge.
        let slot = *slots.entry(h).or_insert_with(|| {
            if homes.len() > 1 {
                let mut at = [0.0f32; 3];
                for &p in &homes {
                    let o = &orbits[p as usize];
                    at = [at[0] + o.radius, at[1] + o.angle, at[2] + o.height];
                }
                let k = homes.len() as f32;
                let jitter = |salt| (chance(h, salt) - 0.5) * 90.0;
                return [at[0] / k + jitter(14), at[1] / k + jitter(15) * 0.6, at[2] / k + jitter(16), 1.0];
            }
            // The mean direction of its memories, by where their systems are on the disc.
            let (mut x, mut z, mut r) = (0.0f32, 0.0f32, 0.0f32);
            for &m in &memories {
                let mut at = m;
                while orbits[at].parent != NONE && orbits[orbits[at].parent as usize].parent != NONE {
                    at = orbits[at].parent as usize;
                }
                x += orbits[at].angle.cos();
                z += orbits[at].angle.sin();
                r += orbits[at].radius;
            }
            let k = memories.len().max(1) as f32;
            let side = if chance(h, 17) < 0.5 { -1.0 } else { 1.0 };
            let angle = z.atan2(x) + (chance(h, 18) - 0.5) * 0.6;
            [r / k * (0.8 + 0.4 * chance(h, 19)), angle, side * (10.0 + 18.0 * chance(h, 20)), 0.0]
        });
        orbits[i] = if slot[3] == 1.0 || home == NONE {
            Orbit { parent: NONE, radius: slot[0], angle: slot[1], height: slot[2], ..Orbit::default() }
        } else {
            let d = disc(hash[home as usize]);
            Orbit { parent: home, radius: slot[0], angle: slot[1], height: slot[2], speed: d.speed, tilt: d.tilt, lean: d.lean }
        };
    }
}

/// Gives the stars of `new` the orbits they had in `old`, unless they now circle another
/// star or are on another ring. Those that came take a place beside, not on, the others.
pub fn keep(old: (&Graph, &Layout), new: &Graph, layout: &mut Layout) {
    let before: HashMap<&str, usize> = old.0.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let circles = |g: &Graph, parent: u32| g.nodes.get(parent as usize).map(|n| n.id.clone());
    for (i, node) in new.nodes.iter().enumerate() {
        let now = layout.orbits[i];
        let had = before.get(node.id.as_str()).map(|&k| old.1.orbits[k]);
        layout.orbits[i] = match had {
            Some(o) if circles(old.0, o.parent) == circles(new, now.parent) && (o.tilt, o.lean) == (now.tilt, now.lean) => {
                Orbit { parent: now.parent, ..o }
            }
            _ if now.parent == NONE => now,
            _ => Orbit { angle: now.angle + 0.2 + 0.6 * chance(key(&node.id), 27), ..now },
        };
    }
}

/// The chosen star in the middle and one ring for each step, circling like a solar system.
pub fn solar(g: &Graph, depth: &[u8]) -> Layout {
    let mut rings: BTreeMap<u8, Vec<u32>> = BTreeMap::new();
    for (i, &d) in depth.iter().enumerate() {
        rings.entry(d).or_default().push(i as u32);
    }
    let mut orbits = vec![Orbit { parent: NONE, ..Orbit::default() }; g.nodes.len()];
    let centre = rings.get(&0).and_then(|r| r.first().copied()).unwrap_or(0);
    let mut inner = 0.0f32;
    for (&d, ring) in rings.iter().filter(|(&d, _)| d > 0) {
        // Wide enough that its stars are not on top of one another.
        let radius = (inner + 46.0).max(ring.len() as f32 * 6.0 / TAU);
        let band = (ring.len() as f32 / 8.0).min(26.0);
        for (k, &i) in ring.iter().enumerate() {
            let h = key(&g.nodes[i as usize].id);
            orbits[i as usize] = Orbit {
                parent: centre,
                radius: radius + (chance(h, 21) - 0.5) * band,
                angle: TAU * k as f32 / ring.len() as f32 + f32::from(d),
                height: (chance(h, 22) - 0.5) * (3.0 + band),
                speed: TAU / (70.0 + 60.0 * f32::from(d)),
                tilt: 0.12 * f32::from(d - 1),
                lean: f32::from(d) * 2.1,
            };
        }
        inner = radius + band / 2.0;
    }
    Layout { orbits, galaxies: Vec::new() }
}

/// One galaxy alone, as it is in the sky, with every group of its code and every part
/// circling its group.
pub fn alone(g: &Graph, slots: &mut Slots) -> Layout {
    let mut own = slots.clone();
    // A topic shared with other projects belongs to this galaxy's halo here.
    for s in g.nodes.iter().filter(|s| s.kind == Kind::Topic) {
        if own.get(&key(&s.id)).is_some_and(|v| v[3] == 1.0) {
            own.remove(&key(&s.id));
        }
    }
    let mut without_parts = g.clone();
    // Parts hang on their group, not on the disc.
    for s in without_parts.nodes.iter_mut().filter(|s| s.kind == Kind::Part) {
        s.home = NONE;
    }
    let mut layout = sky(&without_parts, &mut own);
    let shift = layout.galaxies.first().map(|g| layout.orbits[g.core as usize]).unwrap_or_default();
    for o in layout.orbits.iter_mut().filter(|o| o.parent == NONE) {
        o.radius -= shift.radius;
        o.angle -= shift.angle;
        o.height -= shift.height;
    }
    let mut members: HashMap<u32, u32> = HashMap::new();
    for (i, s) in g.nodes.iter().enumerate() {
        if s.kind != Kind::Part || s.home == NONE {
            continue;
        }
        let h = key(&s.id);
        let k = members.entry(s.home).or_default();
        let group = layout.orbits[s.home as usize];
        layout.orbits[i] = Orbit {
            parent: s.home,
            radius: 3.5 + 1.7 * (*k as f32 + 0.5).sqrt(),
            angle: *k as f32 * GOLDEN,
            height: (chance(h, 23) - 0.5) * 3.0,
            speed: TAU / (50.0 + 70.0 * chance(h, 24)),
            tilt: group.tilt + (chance(h, 25) - 0.5) * 0.5,
            lean: group.lean,
        };
        *k += 1;
    }
    // Groups with many parts need more room than a ring of single stars.
    let inner = layout.galaxies.first().map_or(60.0, |g| g.radius);
    let mut hearts: Vec<(u32, u32)> = members.iter().map(|(&heart, &k)| (heart, k)).collect();
    hearts.sort_unstable_by_key(|&(heart, k)| (std::cmp::Reverse(k), heart));
    let (mut radius, mut angle, mut widest) = (0.0f32, 0.0f32, 0.0f32);
    for (heart, k) in hearts {
        let size = 3.5 + 1.7 * (k as f32).sqrt();
        if radius == 0.0 || angle + size * 2.2 / radius > TAU {
            radius = if radius == 0.0 { inner + 26.0 + size } else { radius + widest + size + 6.0 };
            (angle, widest) = (0.0, size);
        }
        let o = &mut layout.orbits[heart as usize];
        o.radius = radius;
        o.angle = angle + size * 1.1 / radius;
        angle += size * 2.2 / radius;
    }
    layout
}
