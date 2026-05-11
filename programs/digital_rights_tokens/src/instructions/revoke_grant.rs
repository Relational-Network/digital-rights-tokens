// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use anchor_lang::prelude::*;

use crate::error::DrtError;
use crate::events::RightRevoked;
use crate::seeds::{DRT_SEED, GRANT_SEED, POOL_SEED};
use crate::state::{DrtConfig, Grant, Pool};

#[derive(Accounts)]
#[instruction(commitment: [u8; 32])]
pub struct RevokeGrant<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        has_one = owner @ DrtError::Unauthorized,
        seeds = [POOL_SEED, pool.uuid.as_ref()],
        bump = pool.bump,
    )]
    pub pool: Account<'info, Pool>,

    #[account(
        has_one = pool @ DrtError::DrtPoolMismatch,
        seeds = [DRT_SEED, pool.key().as_ref(), drt_config.right_id.as_ref()],
        bump = drt_config.bump,
    )]
    pub drt_config: Account<'info, DrtConfig>,

    #[account(
        mut,
        close = owner,
        has_one = drt_config @ DrtError::GrantDrtMismatch,
        seeds = [GRANT_SEED, commitment.as_ref()],
        bump = grant.bump,
    )]
    pub grant: Account<'info, Grant>,
}

pub fn revoke_grant_handler(ctx: Context<RevokeGrant>, commitment: [u8; 32]) -> Result<()> {
    let now = Clock::get()?.unix_timestamp;
    emit!(RightRevoked {
        pool: ctx.accounts.pool.key(),
        drt_config: ctx.accounts.drt_config.key(),
        commitment,
        revoked_at: now,
    });
    Ok(())
}
