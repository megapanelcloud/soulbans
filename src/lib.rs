//! SoulBans: bans, kicks, timeouts, chat bans and warnings for Soulshale. This file only
//! starts the plugin and registers it.

mod actions;
mod commands;
mod config;
mod core;
mod events;
mod feedback;
mod logic;
mod menus;
mod messages;
mod placeholders;
mod protection;
mod storage;
mod texts;
mod tools;
mod vanilla;
mod web;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use soulshale_plugin::{
    Concurrent, ConcurrentPlugin, Ctx, Load, Owner, Result, data_dir, error, info, scheduler,
};

use crate::core::{Core, now};

/// Ticks between two looks at the server's ban list.
const TAKE_OVER_PERIOD: u64 = 100;

struct SoulBans {
    core: Arc<Core>,
    web: web::State,
}

/// Keeps the server's ban list in step and writes what is still queued.
fn tend(core: &Arc<Core>) {
    vanilla::sync(core, true);
    core.flush();
}

impl ConcurrentPlugin for SoulBans {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        load.config(config::DEFAULT).map(drop).unwrap_or_else(|e| {
            // The plugin starts all the same, with what it can read.
            error!("config.toml: {e}");
        });
        let core = Arc::new(Core::open(data_dir()?));
        commands::register(load)?;
        events::register(load)?;
        placeholders::register(&core)?;
        web::register(load)?;
        tools::register(load)?;
        Ok(SoulBans {
            core,
            web: web::State::default(),
        })
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        // In the background: a long list must not hold the start up.
        let core = Arc::clone(&self.core);
        scheduler::run_async(move || tend(&core))?;
        let core = Arc::clone(&self.core);
        scheduler::every(
            Owner::Background,
            TAKE_OVER_PERIOD,
            TAKE_OVER_PERIOD,
            move |_| {
                tend(&core);
                Ok(())
            },
        )?;
        let bans = self.core.book().bans(now()).len();
        info!("{bans} bans in force");
        Ok(())
    }

    fn disable(&self, ctx: &Ctx<'_>) -> Result<()> {
        // A pass under way ends: the server waits for it before it exits.
        self.core.stopping.store(true, Ordering::Release);
        // A change under way ends first and is written below; no later one is taken, so that
        // a reloaded SoulBans finds every record in the file.
        drop(self.core.book());
        menus::close_all(&self.core, ctx);
        vanilla::finish(&self.core);
        self.core.staff.write();
        self.core.flush();
        Ok(())
    }
}

soulshale_plugin::export_plugin!(concurrent SoulBans);
