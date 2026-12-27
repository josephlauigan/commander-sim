//! `cardgen export`: write `data/cards.json` and `data/decks.json` (the files the engine loads) from the data files,
//! the Scryfall cache and the deck lists. The files have the layout `sim-core::export` reads; the output is
//! deterministic: the same inputs give the same bytes.

use crate::cardinfo;
use crate::cd::{Cd, strs};
use crate::data::{self, FormatDef, Hooks, MyDeck, Project};
use crate::decks::{self, PoolDeck};
use crate::json::{self, J, Obj};
use crate::obj;
use crate::scryfall::{self, Cache};
use crate::sources::{self, Built, Wanted};
use std::collections::{BTreeMap, BTreeSet};

/// Everything read from disk.
pub struct Inputs {
    pub project: Project,
    pub carddb: Vec<data::CardDbLine>,
    pub overrides: Vec<(String, data::Entry)>,
    pub hooks: BTreeMap<String, Hooks>,
    pub my: Vec<MyDeck>,
    pub formats: Vec<FormatDef>,
    pub my_cards: Vec<(String, Vec<String>)>,
    pub pool: Vec<PoolDeck>,
    pub cache: Cache,
}

impl Inputs {
    pub fn load(project: &Project) -> Result<Inputs, String> {
        let my = data::load_my_decks(project)?;
        let formats = data::load_formats(project)?;
        let mut my_cards = vec![];
        for d in &my {
            my_cards.push((d.key.clone(), decks::load(&decks::deck_path(project, d))?));
        }
        Ok(Inputs {
            project: project.clone(),
            carddb: data::load_carddb(project)?,
            overrides: data::load_overrides(project)?,
            hooks: data::load_hooks(project)?,
            my,
            formats,
            my_cards,
            pool: decks::load_pool(project)?,
            cache: Cache::load(&project.data("scryfall_cache.json"))?,
        })
    }

    /// the cards the lists name (and the commanders)
    pub fn wanted(&self) -> Wanted {
        let main: BTreeSet<String> = self.my_cards.iter().flat_map(|(_, c)| c.iter().cloned()).collect();
        let mut played = main.clone();
        for d in &self.pool {
            played.extend(d.cards.iter().cloned());
        }
        // cards of the retired omnath deck (2026-10-25) that no other list plays: their card code and tests stay, so
        // they keep their card data and tag edits (Karplusan's pain, Silhana's dork=G; Shatterskull is double-faced)
        played.extend(["Karplusan Forest", "Silhana Starfletcher", "Shatterskull Smashing"].map(String::from));
        // Bone Miser: played only by the retired gix seat since the four-deck reshuffle (2026-12-11); its pool_remove_tags
        // override applies only to a played card, so it stays in `played`
        played.insert("Bone Miser".to_string());
        // The Mightstone and Weakstone: left every list in the 2026-12-20 Jin-Gitaxias rebuild, but its card code and tests
        // (the artifact-only mana, tag `pstone`) stay, and tag edits apply only to a played card
        played.insert("The Mightstone and Weakstone".to_string());
        let mut extra: BTreeSet<String> = self.my.iter().map(|d| d.commander.clone()).collect();
        extra.extend(self.my.iter().filter_map(|d| d.commander2.clone()));
        extra.extend(self.pool.iter().map(|d| d.commander.clone()));
        extra.extend(self.pool.iter().filter_map(|d| d.commander2.clone()));
        extra.extend(self.cache.names());
        // cards whose card code is kept after the deck that played them was retired (the titania deck, 2026-10-19):
        // double-faced, so the cache names them "A // B" and only a deck list would have asked for the front face
        extra.extend(["Studious First-Year", "Infestation Expert"].map(String::from));
        // double-faced, kept after the Thanos artifacts-and-Dragons list was retired (2026-11-13): the cache names it
        // "Nicol Bolas, the Ravager // Nicol Bolas, the Arisen", and Aragorn-era card code asks for the front face
        extra.extend(["Nicol Bolas, the Ravager"].map(String::from));
        // cards modeled before any deck plays them (swap tests name them): Priest of Gix (2026-10-19)
        extra.insert("Priest of Gix".to_string());
        // Witch of the Moors (2026-11-07: JD pulled it; tested in Sheoldred with --swap)
        extra.insert("Witch of the Moors".to_string());
        // the six cards Garth One-Eye names (2026-11-04); Disenchant and Terror are in pool lists, the other four in none.
        // Black Lotus is also the token Arzakon's -3 makes (2026-11-23), so it stays if Garth is retired
        extra.extend(["Black Lotus", "Braingeyser", "Regrowth", "Shivan Dragon"].map(String::from));
        // Arzakon: card code and tests before any deck lists it (2026-11-23)
        extra.insert("Arzakon".to_string());
        // Dockside Extortionist: modelled and tested before the tymna_thrasios deck listed it (2026-11-23; banned in Commander,
        // legal in Cali); kept so the record exists whichever deck lists it
        extra.insert("Dockside Extortionist".to_string());
        // the Karn, Gilded Guardian deck (key karn_gilded): its nine cards with no record are modelled before the deck is
        // registered (2026-11-24), as for Yoshimaru and Arzakon, so the card data exists whichever deck lists them
        extra.extend(
            [
                "Karn, Gilded Guardian",
                "Transguild Courier",
                "Infinite Guideline Station",
                "Breya, Etherium Shaper",
                "Gold-Forged Thopteryx",
                "Shorikai, Genesis Engine",
                "The Reaper, King No More",
                "Herd Heirloom",
                "Twitching Doll",
            ]
            .map(String::from),
        );
        // Snapcaster Mage: modelled before a deck lists it (2026-11-27), so the card data exists whichever deck lists it
        extra.insert("Snapcaster Mage".to_string());
        // Diamond Mare: modelled before a deck lists it (2026-11-27), so the card data exists whichever deck lists it
        extra.insert("Diamond Mare".to_string());
        // Village Bell-Ringer, Eyeless Watcher and Kozilek's Predator: modelled before a deck lists them (2026-12-07), so the
        // card data exists whichever deck lists them
        extra.extend(["Village Bell-Ringer", "Eyeless Watcher", "Kozilek's Predator"].map(String::from));
        // Wasteland and Umezawa's Jitte: modelled before the karn_reforged deck lists them (2026-11-26), so the card data
        // exists whichever deck lists them
        extra.extend(["Wasteland", "Umezawa's Jitte"].map(String::from));
        // cards modeled before the Yoshimaru/Tymna deck is registered (it needs them in the card data first)
        extra.extend(
            [
                "Yoshimaru, Ever Faithful",
                "Kambal, Consul of Allocation",
                "Minas Tirith",
                "Elspeth, Knight-Errant",
                "The Seriema",
                "Sorin, Vengeful Bloodlord",
                "Syr Vondam, Sunstar Exemplar",
                "Gandalf the White",
                "Sunpearl Kirin",
            ]
            .map(String::from),
        );
        Wanted { main, played, extra }
    }

    /// every card name the lists need that is not in the cache yet (nor hand-tagged, unless a pool deck plays it:
    /// `cardgen validate` checks pool decks against Scryfall's records, hand-tagged or not)
    pub fn uncached(&self) -> Vec<String> {
        let hand: BTreeSet<&str> = self.carddb.iter().map(|l| l.name.as_str()).collect();
        let pool: BTreeSet<&str> = self.pool.iter().flat_map(|d| d.cards.iter().map(String::as_str)).collect();
        let w = self.wanted();
        let mut v: Vec<String> = w
            .played
            .iter()
            .chain(w.extra.iter())
            .filter(|n| (!hand.contains(n.as_str()) || pool.contains(n.as_str())) && !self.cache.contains(n))
            .cloned()
            .collect();
        v.sort();
        v.dedup();
        v
    }

    pub fn build(&self) -> Built {
        sources::build(&self.carddb, &self.overrides, &self.cache, &self.wanted())
    }
}

fn sorted_strs(v: &[String]) -> J {
    let mut s: Vec<&String> = v.iter().collect();
    s.sort();
    J::Arr(s.into_iter().map(|x| J::from(x.as_str())).collect())
}

/// Scryfall's record of a hand-tagged card: by name, or by front face for a double-faced card
fn scryfall_of<'a>(cd: &Cd, cache: &'a Cache) -> Option<&'a J> {
    cache.get(&cd.name).or_else(|| cache.get(cd.name.split(" // ").next().unwrap_or(&cd.name)))
}

/// the Game Changer flag: a card built from Scryfall carries it; a hand-tagged card (or a pool card made from one) has
/// none, so it takes Scryfall's, and stays null only when Scryfall has no record of it
fn game_changer(cd: &Cd, cache: &Cache) -> J {
    match (cd.game_changer, scryfall_of(cd, cache)) {
        (Some(g), _) => J::from(g),
        (None, Some(r)) => J::from(r.get("game_changer").is_some_and(|g| g.truthy())),
        (None, None) => J::Null,
    }
}

/// the colour identity: the same fallback to Scryfall's (its colours in its own order, as for the other cards)
fn identity(cd: &Cd, cache: &Cache) -> J {
    match (&cd.identity, scryfall_of(cd, cache)) {
        (Some(i), _) => J::from(i.as_str()),
        (None, Some(r)) => J::from(r.strs("color_identity").concat()),
        (None, None) => J::Null,
    }
}

/// one card's record in cards.json
pub fn card_record(cd: &Cd, cache: &Cache, hooks: Option<&Hooks>) -> J {
    let land = cd.land();
    let (lt, basic) = if land { cardinfo::land_types(cache, &cd.name) } else { (vec![], false) };
    let hybrid = cardinfo::hybrid(cache, cd);
    let mut events: Vec<&String> = hooks.map(|h| h.events.iter().collect()).unwrap_or_default();
    events.sort();
    let mut out = obj! {
        "name" => cd.name.as_str(),
        "types" => cd.types.as_str(),
        "generic" => cd.generic,
        "pips" => cd.pips.as_str(),
        "tags" => cd.tags.clone(),
        "pow" => cd.pow,
        "tgh" => cd.tgh,
        "bomb" => cd.bomb,
        "dsl" => match &cd.dsl { Some(d) => J::Arr(d.iter().cloned().map(J::Obj).collect()), None => J::Null },
        "start_loyalty" => cd.start_loyalty.clone(),
        "kws" => strs(&cd.kws),
        "subtypes" => strs(&cd.subtypes),
        "protfrom" => cd.protfrom.as_str(),
        "ward" => cd.ward,
        "identity" => identity(cd, cache),
        "game_changer" => game_changer(cd, cache),
        "source" => cd.source.as_str(),
        "unparsed" => J::Arr(cd.unparsed.iter().map(|s| J::from(s.as_str())).collect()),
        "derived" => obj! {"cmc" => cardinfo::mana_value(cd, &hybrid), "land" => land, "creature" => cd.creature(), "instant" => cd.instant(),
            "sorcery" => cd.sorcery(), "perm" => cd.perm()},
        "phyrexian" => cardinfo::phyrexian(cache, cd),
        "hybrid" => J::Arr(hybrid.iter().map(|s| J::from(s.as_str())).collect()),
        "xcount" => cardinfo::xcount(cache, cd),
        "enters_rule" => if land { cardinfo::enters_rule(cache, cd).unwrap_or(J::Null) } else { J::Null },
        "land_types" => J::Arr(lt.iter().map(|s| J::from(s.as_str())).collect()),
        "basic" => basic,
        "python_hooks" => J::Arr(events.into_iter().map(|s| J::from(s.as_str())).collect()),
        "spell_prio" => hooks.is_some_and(|h| h.prio),
    };
    // a colour its cost doesn't show (a colour indicator: Dryad Arbor, Rograkh, Pact of Negation); only those cards
    // carry the field. A split card has none: the engine casts its front half, whose colour its cost shows (709.3b)
    if let Some(r) = scryfall_of(cd, cache).filter(|r| r.s("layout") != Some("split")) {
        let shown = format!("{}{}{}", cd.pips, hybrid.concat(), cardinfo::phyrexian(cache, cd));
        let unshown: String = r.strs("colors").concat().chars().filter(|&c| !shown.contains(c)).collect();
        if !unshown.is_empty() {
            out.set("indicator", unshown.as_str());
        }
    }
    // the targets an instant or sorcery has to have: the front face's, and of a split card either half's
    if (cd.instant() || cd.sorcery())
        && let Some(r) = scryfall_of(cd, cache)
    {
        let faces = r.get("card_faces").and_then(J::as_arr);
        let needs = match faces.filter(|_| r.s("layout") == Some("split")) {
            Some(f) => crate::targets::either_half(&f.iter().filter_map(|f| f.s("oracle_text")).collect::<Vec<_>>()),
            None => {
                let front = faces.and_then(|f| f.first());
                let text = r.s("oracle_text").or_else(|| front.and_then(|f| f.s("oracle_text"))).unwrap_or("");
                crate::targets::required(text, false)
            }
        };
        if let Some(t) = needs {
            out.set("targets", t);
        }
    }
    J::Obj(out)
}

/// the colour identity in WUBRG order
fn ident_of(colors: impl Iterator<Item = char> + Clone) -> String {
    "WUBRG".chars().filter(|c| colors.clone().any(|x| x == *c)).collect()
}

/// the decks.json `formats` object: every format of data/formats.toml by key (the key is not repeated inside it).
/// `banned` is written only for a format whose bans are a list; `ai` for every format.
pub fn formats_doc(formats: &[FormatDef]) -> J {
    J::Obj(Obj(formats
        .iter()
        .map(|f| {
            let mut o = obj! {"name" => f.name.as_str(), "seats" => f.seats, "life" => f.life,
            "first_player_draws" => f.first_player_draws, "bans" => f.bans.as_str()};
            if f.bans == data::Bans::List {
                o.0.push((
                    "banned".to_string(),
                    J::from(f.banned.iter().map(|b| J::from(b.as_str())).collect::<Vec<J>>()),
                ));
            }
            // the AI profile, every format's (Commander's too); `duel` is derived from the seats by the reader
            let go = match f.ai.go_rules {
                sim_core::format::GoRules::T6 => "t6",
                sim_core::format::GoRules::All => "all",
            };
            o.0.push(("ai".to_string(), J::Obj(obj! {"learned_eval" => f.ai.learned_eval, "go_rules" => go})));
            (f.key.clone(), J::Obj(o))
        })
        .collect()))
}

/// the decks.json document
pub fn decks_doc(inp: &Inputs) -> Result<J, String> {
    let mut mine = vec![];
    let mut keys: Vec<&MyDeck> = inp.my.iter().collect();
    keys.sort_by(|a, b| a.key.cmp(&b.key));
    for d in keys {
        let cards = &inp.my_cards.iter().find(|(k, _)| *k == d.key).unwrap().1;
        let mut o = obj! {"key" => d.key.as_str(), "name" => d.name.as_str(), "commander" => d.commander.as_str()};
        if let Some(c2) = &d.commander2 {
            o.0.push(("commander2".to_string(), J::from(c2.as_str()))); // only decks with two commanders carry it
        }
        o.0.push(("ident".to_string(), J::from(ident_of(d.ident.chars()))));
        o.0.push(("tiers".to_string(), J::from(d.tiers.iter().map(|t| J::from(t.as_str())).collect::<Vec<J>>())));
        if d.format != data::DEFAULT_FORMAT {
            o.0.push(("format".to_string(), J::from(d.format.as_str()))); // only a deck outside Commander carries it
        }
        o.0.push(("cards".to_string(), J::from(sorted_strs(cards))));
        mine.push(J::Obj(o));
    }
    let mut pool = vec![];
    for d in &inp.pool {
        let rec = inp
            .cache
            .get(&d.commander)
            .ok_or(format!("pool deck {}: commander {} is not in the card cache", d.key, d.commander))?;
        let mut ids: Vec<char> = rec.strs("color_identity").iter().flat_map(|s| s.chars()).collect();
        let mut o = obj! {"tier" => d.tier.as_str(), "key" => d.key.as_str(), "name" => decks::display_name(&d.commander, d.commander2.as_deref()),
        "commander" => d.commander.as_str()};
        if let Some(c2) = &d.commander2 {
            let rec2 =
                inp.cache.get(c2).ok_or(format!("pool deck {}: commander {} is not in the card cache", d.key, c2))?;
            ids.extend(rec2.strs("color_identity").iter().flat_map(|s| s.chars()));
            o.0.push(("commander2".to_string(), J::from(c2.as_str()))); // partner pairs only, as for your decks
        }
        o.0.push(("ident".to_string(), J::from(ident_of(ids.into_iter()))));
        o.0.push(("cards".to_string(), J::from(sorted_strs(&d.cards))));
        pool.push(J::Obj(o));
    }
    Ok(J::Obj(obj! {"version" => 1, "formats" => formats_doc(&inp.formats), "mine" => mine, "pool" => pool}))
}

pub struct Exported {
    pub cards_json: String,
    pub decks_json: String,
    pub n_cards: usize,
    pub n_decks: usize,
}

/// Build both files' contents. Fails if a listed card has no Scryfall record (run without `--offline` to fetch).
pub fn export(inp: &Inputs) -> Result<Exported, String> {
    let built = inp.build();
    if !built.missing.is_empty() {
        return Err(format!(
            "no Scryfall data for: {} (cardgen export fetches missing cards unless --offline)",
            built.missing.join(", ")
        ));
    }
    let cards: Vec<J> = built.cards.values().map(|cd| card_record(cd, &inp.cache, inp.hooks.get(&cd.name))).collect();
    let decks = decks_doc(inp)?;
    let n_decks = decks.get("mine").and_then(|m| m.as_arr()).map_or(0, |a| a.len())
        + decks.get("pool").and_then(|m| m.as_arr()).map_or(0, |a| a.len());
    let doc = |body: J| format!("{}\n", json::dumps(&body, Some(1), false));
    let n_cards = cards.len();
    Ok(Exported {
        cards_json: doc(J::Obj(obj! {"version" => 1, "cards" => cards})),
        decks_json: doc(decks),
        n_cards,
        n_decks,
    })
}

/// Fetch what the cache lacks (unless offline), then export; refuse a card that runs through two paths
/// (`paths::guard`), else write the files into `out`.
pub fn run(project: &Project, out: &std::path::Path, offline: bool) -> Result<(usize, usize), String> {
    let mut inp = Inputs::load(project)?;
    if !offline {
        let missing = inp.uncached();
        if !missing.is_empty() {
            scryfall::fetch(&mut inp.cache, &missing, true);
            inp.cache.save()?;
        }
    }
    let e = export(&inp)?;
    // Phase 2, one card model: a card that runs through two paths is refused before anything is written
    for note in crate::paths::guard(&inp, &e.cards_json)? {
        eprintln!("{note}");
    }
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    for (f, body) in [("cards.json", &e.cards_json), ("decks.json", &e.decks_json)] {
        std::fs::write(out.join(f), body).map_err(|e| format!("{f}: {e}"))?;
    }
    Ok((e.n_cards, e.n_decks))
}

#[allow(dead_code)]
fn _unused(_: Obj) {}
