//! A permanent that stops being one record and goes on as another (an animated land's creature stand-in and its land,
//! `impls::lands`) is the same object in the rules, so everything that names the old record must name the new one. This
//! is the one place that knows where a `PermId` is kept.
//!
//! What moves: the control effects and `borrowed`; the ring-bearer, per-permanent activation counts, Sagas, Insight,
//! the turn's attackers; the engine's side lists (Auras, flutes, imprints, Karn animations, damage marks, Garland,
//! jailed cards, "entered this turn", batch lists, the transient "what is leaving / being cast" slots); "exiled until it
//! leaves" links; the marks on other permanents that point at it (soulbond, Kyodai, Thran Weaponry, Roil Elemental,
//! Tombstone Stairwell ...); and the triggers that are waiting or on the stack (their source and the object they are
//! about). Attachments (Auras and Equipment) move only when asked: they stay on a parked land while it is animated.
//!
//! The chosen targets of a spell or ability are not renamed by `move_refs` but by `retarget`, which asks of each whether
//! it may still have that target: an object that stopped being a creature is an illegal target of "target creature", and
//! the engine does not test a removal spell's target types again as it resolves, so there the old id (off the battlefield
//! by then) is what makes it fizzle. Combat lists are the caller's business: a permanent that stops or starts being a
//! creature is removed from combat (506.4).
//!
//! `Game` and `Player` are destructured without `..`: a field added to either does not compile here until someone says
//! whether it names permanents.

use crate::engine::choice::{Tgt, TrigChoice};
use crate::hooks::{Call, Sacrificed, TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game, Player, StackKind, Val};
use crate::tag::Tag;

fn one(x: &mut PermId, from: PermId, to: PermId) {
    if *x == from {
        *x = to;
    }
}

fn opt(x: &mut Option<PermId>, from: PermId, to: PermId) {
    if *x == Some(from) {
        *x = Some(to);
    }
}

fn many(v: &mut [PermId], from: PermId, to: PermId) {
    for x in v {
        one(x, from, to);
    }
}

fn val(v: &mut Val, from: PermId, to: PermId) {
    match v {
        Val::Perm(x) => one(x, from, to),
        Val::List(l) => {
            for x in l {
                val(x, from, to);
            }
        }
        _ => {}
    }
}

fn ctx(c: &mut Ctx, from: PermId, to: PermId) {
    opt(&mut c.source, from, to);
    opt(&mut c.host, from, to);
    opt(&mut c.rivaz_permission, from, to);
    opt(&mut c.gy_once, from, to);
    many(&mut c.perms, from, to);
    if let Some(t) = c.trigger.as_deref_mut() {
        trigger(t, from, to);
    }
}

fn trigger(t: &mut Trigger, from: PermId, to: PermId) {
    opt(&mut t.src, from, to);
    match &mut t.act {
        TrigAct::RivazExile { m } | TrigAct::WarpExile { m, .. } | TrigAct::EtbOnce { m, .. } => one(m, from, to),
        TrigAct::Scourge { y, m } => {
            one(y, from, to);
            one(m, from, to);
        }
        TrigAct::Dsl { src, ctx, .. } => {
            one(src, from, to);
            opt(&mut ctx.event_perm, from, to);
        }
        TrigAct::Hook { call, .. } => match call {
            Call::Etb { m, .. } | Call::Leaves { m } | Call::Dies { m, .. } => one(m, from, to),
            Call::CombatDamage { a, .. } => one(a, from, to),
            Call::Tokens { toks: v, .. } | Call::Attack { atk: v, .. } => many(v, from, to),
            Call::Sacrifice { what: Sacrificed::Perm(m), .. } => one(m, from, to),
            _ => {}
        },
        TrigAct::Madness { .. } | TrigAct::GyShuffle { .. } => {}
    }
}

/// every reference to `from` names `to`; with `attached`, what is attached to `from` is attached to `to` as well
pub fn move_refs(g: &mut Game, from: PermId, to: PermId, attached: bool) {
    let Game {
        players,
        perms,
        bf_ver,
        auras,
        flutes,
        imprint,
        gy_now,
        keep_untapped,
        sac_reserved,
        rem_src,
        thief_chain,
        cur_cast,
        line_copy,
        attach_to,
        dying,
        exiling,
        leaving,
        left_copiers,
        entered,
        lands_in,
        control_links,
        garland_list,
        t12_valg,
        batch_dead_listeners,
        batch_entered,
        stack,
        trig_ctl,
        confluence,
        trig_queue,
        dmg_marks,
        land_auras,
        karn_anim,
        resto_target,
        jailed,
        cast_target: _,      // a target: `retarget`
        in_combat: _,        // combat
        blocking: _,         // combat
        new_attackers: _,    // combat
        atk_targets: _,      // combat
        human_walker_atk: _, // combat
        hooks: _,            // the caller lists what has hooks
        probe_wins: _,       // of a probe in progress, never across this
        trig_choice: _,      // targets: `retarget`
        trig_pending: _,     // targets: `retarget`
        animated: _,         // the caller keeps the list of animations
        coat_cache: _,       // rebuilt when `bf_ver` moves
        // (no permanent is named by the rest)
        db: _,
        settings: _,
        registry: _,
        rng: _,
        round: _,
        turn_round: _,
        active: _,
        step: _,
        over: _,
        winner: _,
        wintype: _,
        elim: _,
        monarch: _,
        spear: _,
        pay_for: _,
        tap_cols: _,
        last_cast_etb: _,
        skip_etb: _,
        noregen: _,
        destroyer: _,
        sac_snapshot: _,
        silence: _,
        locks_used: _,
        returns_turn: _,
        returns: _,
        died_turn: _,
        died_count: _,
        treasure_paid: _,
        cast_treasure: _,
        mana_spent: _,
        mana_colored: _,
        spent_keep: _,
        entering_spent: _,
        entry_was_cast: _,
        enter_no: _,
        resolving_src,
        changed: _, // the changes stay on the record they were made on
        aura_put: _,
        uro_escaping: _,
        last_removed: _,
        batch: _,
        marchesa_on: _,
        no_fang: _,
        dsl_on: _,
        land_creatures: _,
        dsl_depth: _,
        selfpt: _,
        pump_live: _,
        fog: _,
        end_combat: _,
        fog_spiders: _,
        ground_noblock: _,
        day_night: _,
        dn_last: _,
        no_prevent: _,
        turn_enter: _,
        stopped: _,
        goldfish: _,
        garland: _,
        marchesa_due: _,
        extra_turns: _,
        doomed_turn: _,
        jar_due: _,
        t45_due: _,
        beheld: _,
        t12_due: _,
        t12_batch: _,
        t12_void: _,
        t12_kept: _,
        t12_pass: _,
        t12_emissary: _,
        t12_gy: _,
        cur_batch: _,
        responding: _,
        stack_pushes: _,
        trig_probe: _,
        trig_current: _,
        object: _,
        objects: _,
        trig_abs: _,
        force_stack_path: _,
        trig_choosing: _,
        probe_chooses: _,
        ttgt_full: _,
        discard_events: _,
        discard_ev: _,
        draw_ord: _,
        trig_copies: _,
        last_counter: _,
        bounced_spell: _,
        unc_cast: _,
        free_counter: _,
        resolving: _,
        work: _,
        work_cap: _,
        board_cap: _,
        in_search: _,
        jeska_mana: _,
        line_no_setup: _,
        breach_dry: _,
        search_from: _,
        log: _,
        humans: _,
        link: _,
        search_tape: _,
        last_x: _,
        trig_orders: _,
        forced_attack: _,
        release_attack: _,
        search_n: _,
        search_work: _,
        combo_spell: _,
        exile_intent: _,
        gifts_intent: _,
        damage_batch: _,
        t6_going: _,
        plan_for: _,
        lattice_lock: _,
        coat: _,
        lineage: _,
        hybrid_paid: _,
        answered: _,
        leyline_deck: _,
        monument_deck: _,
        in_rtf: _,
        chatter_depth: _,
        blink_depth: _,
        sphinx_depth: _,
        bond_depth: _,
        deaths_turn: _,
        zur_due: _,
        eot_returns: _,
        t0c: _,
        t12lp: _,
        audit: _,
        probe_audit: _,
        draining_copies: _,
    } = g;
    for p in players {
        let Player {
            exile,
            borrowed,
            act_uses,
            ring_bearer,
            sagas,
            insight,
            attackers,
            lands: _,        // the caller lists it (`control::relist`)
            phased_lands: _, // the caller lists it (`control::relist`)
            perms: _,        // the caller lists it (`control::relist`)
            // (no permanent is named by the rest)
            id: _,
            key: _,
            name: _,
            ident: _,
            cmd: _,
            cmd2: _,
            deck_names: _,
            novel_outlets: _,
            lib_win_pending: _,
            fblthp_armed: _,
            dd_novel: _,
            library: _,
            hand: _,
            gy: _,
            life: _,
            start_life: _,
            alive: _,
            turns: _,
            cmd_in_zone: _,
            tax: _,
            cmd_dmg: _,
            cmd2_in_zone: _,
            tax2: _,
            cmd2_dmg: _,
            visitor_busy: _,
            visitor_pending: _,
            tokens: _,
            poison: _,
            mana: _,
            pool: _,
            extra_combats: _,
            combat_no: _,
            spells_this_turn: _,
            land_played: _,
            lands_played: _,
            land_turn: _,
            pump: _,
            pumpadd: _,
            trample: _,
            combo_tried: _,
            haste_all: _,
            decked: _,
            killer: _,
            last_src: _,
            ring_prot: _,
            life_locked: _,
            life_lock_eot: _,
            last_kind: _,
            death_kind: _,
            t6: _,
            hit_turn: _,
            search_cost: _,
            stagger: _,
            lost_turn: _,
            gained_turn: _,
            creature_died: _,
            tok_made: _,
            goblins_in: _,
            speed: _,
            speed_rose: _,
            emblems: _,
            agent_ids: _,
            betrayed: _,
            left_turn: _,
            gy_left: _,
            nc_dmg_this: _,
            nc_dmg_last: _,
            flag_turn: _,
            sorc_flash: _,
            grudge: _,
            dungeon: _,
            dungeons_done: _,
            cast_names: _,
            cast_turns: _,
            cast_logged: _,
            seen: _,
            flow_src: _,
            draw_st: _,
            draw_n: _,
            drawn_cards: _,
            miracle: _,
            urabrask: _,
            scry_turn: _,
            veil_turn: _,
            impulse: _,
            free_play: _,
            milled_keys: _,
            ozolith_counters: _,
            removed_bombs: _,
            regen_turn: _,
            lost_names: _,
            discarded_turn: _,
            discard_pending: _,
            madness_wait: _,
            discard_log: _,
            extra_land_now: _,
            cast_locks: _,
            mistrise_next: _,
            pact_debts: _,
            pacts: _,
            glimpse: _,
            turn_casts: _,
            is_cast_n: _,
            galvanic: _,
            ral_copy: _,
            stolen: _,
            yawg: _,
            yawg_gy: _,
            drain_mana: _,
            delayed_draws: _,
            to_top: _,
            known_top: _,
            tutored: _,
            plan_tutor: _,
            plan_x: _,
            last_turn_end: _,
            gy_start: _,
            chasm_age: _,
            atk_count: _,
            cmd_atk: _,
            neriv: _,
            suspended: _,
            t0s: _,
            impulse_long: _,
            erebos_t: _,
            nomax_turn: _,
            skip_turns: _,
            unbl_all: _,
            elspeth_emblem: _,
            milestone: _,
            first_bomb: _,
            stats: _,
            hw: _,
            rebound: _,
            necro_wait: _,
            fb_grant: _,
            gy_grant: _,
            strip_turn: _,
            arch_t: _,
            ring_level: _,
            adv_done: _,
            combo_turn: _,
            yawg_loop: _,
            locked_name: _,
            conduit_lock: _,
            oath_return: _,
            muld_used: _,
            loop_turn: _,
            te_used: _,
            clamp_t: _,
            clamp_n: _,
            loyalist_turn: _,
            attacking: _,
            valakut_cards: _,
            bcg_turn: _,
            purph_turn: _,
            glimpse_turn: _,
            thirst_kicked: _,
            experience: _,
            energy: _,
            art_tok: _,
            unearthed: _,
            marchesa_batch: _,
        } = p;
        many(borrowed, from, to);
        opt(ring_bearer, from, to);
        many(attackers, from, to);
        for s in sagas {
            one(&mut s.0, from, to);
        }
        if let Some(i) = insight.as_mut() {
            one(&mut i.1, from, to);
        }
        if act_uses.keys().any(|k| k.0 == from) {
            *act_uses = act_uses.drain(..).map(|((m, i), v)| ((if m == from { to } else { m }, i), v)).collect();
        }
        for i in 0..exile.len() {
            opt(&mut exile.obj_mut(i).until, from, to);
        }
    }
    for k in control_links {
        one(&mut k.stolen, from, to);
        one(&mut k.anchor, from, to);
    }
    for x in garland_list {
        one(&mut x.1, from, to);
    }
    many(auras, from, to);
    for x in flutes {
        one(&mut x.0, from, to);
    }
    for x in imprint {
        one(&mut x.0, from, to);
    }
    if let Some(x) = gy_now.as_mut() {
        opt(&mut x.2, from, to);
    }
    many(keep_untapped, from, to);
    opt(sac_reserved, from, to);
    opt(rem_src, from, to);
    many(thief_chain, from, to);
    if let Some(x) = cur_cast.as_mut() {
        ctx(&mut x.1, from, to);
    }
    opt(line_copy, from, to);
    opt(attach_to, from, to);
    opt(resolving_src, from, to);
    opt(dying, from, to);
    opt(exiling, from, to);
    opt(leaving, from, to);
    many(left_copiers, from, to);
    for x in entered.iter_mut().chain(lands_in.iter_mut()) {
        one(&mut x.1, from, to);
    }
    opt(t12_valg, from, to);
    for x in batch_dead_listeners.iter_mut().chain(batch_entered.iter_mut()) {
        one(&mut x.1, from, to);
    }
    for s in stack {
        ctx(&mut s.ctx, from, to);
    }
    for t in trig_queue {
        trigger(t, from, to);
    }
    if let Some(x) = trig_ctl.as_mut() {
        one(&mut x.0, from, to);
    }
    if let Some(x) = confluence.as_mut() {
        many(&mut x.1, from, to);
    }
    for x in dmg_marks {
        one(&mut x.0, from, to);
    }
    for x in land_auras {
        one(&mut x.0, from, to);
        one(&mut x.1, from, to);
    }
    for x in karn_anim {
        one(&mut x.1, from, to);
    }
    opt(resto_target, from, to);
    for x in jailed {
        val(&mut x.1, from, to);
    }
    for x in perms.iter_mut() {
        if attached {
            opt(&mut x.attached, from, to);
        }
        for v in x.data.values_mut() {
            val(v, from, to);
        }
        if let Some(was) = x.land_was.as_deref_mut() {
            if attached {
                opt(&mut was.perm.attached, from, to);
            }
            for v in was.perm.data.values_mut() {
                val(v, from, to);
            }
        }
    }
    *bf_ver += 1;
}

/// The record that stands for permanent `m` now: a land parked under a creature is that creature (`lands::animate`).
pub fn standing(g: &Game, m: PermId) -> PermId {
    g.animated.iter().find(|a| a.2 == m).map_or(m, |a| a.1)
}

/// May a spell or activated ability of `p` that targets a permanent have land `l`, which is no longer a creature, as that
/// target? (A spell that may target any permanent, or a land, keeps it; "target creature" does not.)
fn may_keep(g: &Game, p: PlayerId, card: Option<CardId>, ctx: &Ctx, l: PermId) -> bool {
    if ctx.dsl_ab.is_some() {
        return crate::dsl::filter_takes(g, p, card, ctx, l);
    }
    let Some(c) = card else { return false };
    if let Some(spec) = crate::impls::common::cast_target_spec(g, c) {
        return crate::impls::common::cast_target_legal(g, p, c, spec, Some(l));
    }
    let tags = &g.db.get(c).tags;
    if let Some(kind) = tags.str(Tag::Rem) {
        let tgt = tags.str(Tag::Tgt).unwrap_or("c");
        return crate::engine::removal::aura_reaches_land(g, kind, l)
            || (tgt != "nl" && crate::human::legal::tgt_ok(g, tgt, l));
    }
    crate::dsl::filter_takes(g, p, card, ctx, l)
}

fn choice(c: &mut TrigChoice, from: PermId, to: PermId) {
    for (_, t) in &mut c.targets {
        if *t == Tgt::Perm(from) {
            *t = Tgt::Perm(to);
        }
    }
}

fn targets(c: &mut Ctx, from: PermId, to: PermId) {
    opt(&mut c.target, from, to);
    many(&mut c.perms, from, to);
}

/// `from` goes on as `to` for the targets of spells and abilities. `creature_ended`: it stopped being a creature, so a
/// spell or activated ability keeps it only if it may target it as it now is (`may_keep`). A trigger's targets always
/// move: it checks each again, by its own filter, as it resolves (`engine::choice`)
pub fn retarget(g: &mut Game, from: PermId, to: PermId, creature_ended: bool) {
    let keeps: Vec<bool> = g
        .stack
        .iter()
        .map(|s| !creature_ended || s.kind == StackKind::Trigger || may_keep(g, s.controller, s.card, &s.ctx, to))
        .collect();
    let casting = g.cur_cast.as_ref().is_some_and(|x| {
        let caster = x.1.caster.or(g.active).unwrap_or(PlayerId(0));
        !creature_ended || may_keep(g, caster, Some(x.0), &x.1, to)
    });
    if casting && let Some(x) = g.cur_cast.as_mut() {
        targets(&mut x.1, from, to);
        opt(&mut g.cast_target, from, to);
    }
    for (s, keep) in g.stack.iter_mut().zip(keeps) {
        if !keep {
            continue;
        }
        targets(&mut s.ctx, from, to);
        if let Some(c) = s.ctx.trigger.as_deref_mut().and_then(|t| t.choice.as_deref_mut()) {
            choice(c, from, to);
        }
    }
    for c in g.trig_queue.iter_mut().filter_map(|t| t.choice.as_deref_mut()) {
        choice(c, from, to);
    }
    if let Some(c) = g.trig_choice.as_deref_mut() {
        choice(c, from, to);
    }
    for c in &mut g.trig_pending {
        choice(c, from, to);
    }
}
