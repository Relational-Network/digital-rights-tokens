// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use anchor_lang::prelude::*;

use crate::error::DrtError;
use crate::events::PoolSealed as PoolSealedEvent;
use crate::seeds::POOL_SEED;
use crate::state::Pool;

#[derive(Accounts)]
pub struct SealPool<'info> {
    pub owner: Signer<'info>,

    #[account(
        mut,
        has_one = owner @ DrtError::Unauthorized,
        seeds = [POOL_SEED, pool.uuid.as_ref()],
        bump = pool.bump,
    )]
    pub pool: Account<'info, Pool>,
}

pub fn seal_pool_handler(ctx: Context<SealPool>) -> Result<()> {
    let pool = &mut ctx.accounts.pool;
    require!(!pool.sealed, DrtError::PoolSealed);
    pool.sealed = true;

    emit!(PoolSealedEvent {
        pool: pool.key(),
        sealed_at: Clock::get()?.unix_timestamp,
    });

    Ok(())
}
