// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use anchor_lang::prelude::*;

use crate::events::PoolCreated;
use crate::seeds::POOL_SEED;
use crate::state::Pool;

#[derive(Accounts)]
#[instruction(pool_id: [u8; 16])]
pub struct CreatePool<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        init,
        payer = owner,
        space = 8 + Pool::SIZE,
        seeds = [POOL_SEED, pool_id.as_ref()],
        bump,
    )]
    pub pool: Account<'info, Pool>,

    pub system_program: Program<'info, System>,
}

pub fn create_pool_handler(ctx: Context<CreatePool>, pool_id: [u8; 16]) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    let pool = &mut ctx.accounts.pool;
    pool.uuid = pool_id;
    pool.owner = ctx.accounts.owner.key();
    pool.created_at = now;
    pool.sealed = false;
    pool.bump = ctx.bumps.pool;

    emit!(PoolCreated {
        pool: pool.key(),
        uuid: pool_id,
        owner: pool.owner,
        created_at: now,
    });

    Ok(())
}
