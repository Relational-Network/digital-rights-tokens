// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use anchor_lang::prelude::*;
use anchor_spl::token::{self, Burn, Mint, Token, TokenAccount};

use crate::error::DrtError;
use crate::events::RightGranted;
use crate::seeds::{DRT_SEED, GRANT_SEED, POOL_SEED};
use crate::state::{DrtConfig, Grant, Pool};

#[derive(Accounts)]
#[instruction(commitment: [u8; 32])]
pub struct GrantRight<'info> {
    #[account(
        seeds = [POOL_SEED, pool.uuid.as_ref()],
        bump = pool.bump,
    )]
    pub pool: Account<'info, Pool>,

    #[account(
        has_one = pool @ DrtError::DrtPoolMismatch,
        has_one = mint @ DrtError::DrtMintMismatch,
        seeds = [DRT_SEED, pool.key().as_ref(), drt_config.right_id.as_ref()],
        bump = drt_config.bump,
    )]
    pub drt_config: Account<'info, DrtConfig>,

    #[account(mut)]
    pub mint: Account<'info, Mint>,

    #[account(mut)]
    pub holder: Signer<'info>,

    #[account(
        mut,
        associated_token::mint = mint,
        associated_token::authority = holder,
    )]
    pub holder_ata: Account<'info, TokenAccount>,

    #[account(
        init,
        payer = holder,
        space = 8 + Grant::SIZE,
        seeds = [GRANT_SEED, commitment.as_ref()],
        bump,
    )]
    pub grant: Account<'info, Grant>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

pub fn grant_right_handler(ctx: Context<GrantRight>, commitment: [u8; 32]) -> Result<()> {
    // Burn one DRT from the holder's ATA.
    token::burn(
        CpiContext::new(
            ctx.accounts.token_program.key(),
            Burn {
                mint: ctx.accounts.mint.to_account_info(),
                from: ctx.accounts.holder_ata.to_account_info(),
                authority: ctx.accounts.holder.to_account_info(),
            },
        ),
        1,
    )?;

    let now = Clock::get()?.unix_timestamp;
    let drt_config_key = ctx.accounts.drt_config.key();
    let pool_key = ctx.accounts.pool.key();
    let bump = ctx.bumps.grant;

    let grant = &mut ctx.accounts.grant;
    grant.drt_config = drt_config_key;
    grant.granted_at = now;
    grant.bump = bump;

    emit!(RightGranted {
        pool: pool_key,
        drt_config: drt_config_key,
        commitment,
        granted_at: now,
    });

    Ok(())
}
