// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use anchor_lang::prelude::*;
use anchor_spl::associated_token::AssociatedToken;
use anchor_spl::token::{
    self, set_authority, spl_token::instruction::AuthorityType, Mint, MintTo, SetAuthority, Token,
    TokenAccount,
};

use crate::error::DrtError;
use crate::events::DrtRegistered;
use crate::seeds::{DRT_SEED, MINT_SEED, POOL_SEED};
use crate::state::{DrtConfig, Pool, MAX_CODE_REPO_URL_LEN};

#[derive(Accounts)]
#[instruction(right_id: [u8; 16])]
pub struct RegisterDrt<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(
        has_one = owner @ DrtError::Unauthorized,
        constraint = !pool.sealed @ DrtError::PoolSealed,
        seeds = [POOL_SEED, pool.uuid.as_ref()],
        bump = pool.bump,
    )]
    pub pool: Account<'info, Pool>,

    #[account(
        init,
        payer = owner,
        space = 8 + DrtConfig::SIZE,
        seeds = [DRT_SEED, pool.key().as_ref(), right_id.as_ref()],
        bump,
    )]
    pub drt_config: Account<'info, DrtConfig>,

    #[account(
        init,
        payer = owner,
        seeds = [MINT_SEED, pool.key().as_ref(), right_id.as_ref()],
        bump,
        mint::decimals = 0,
        mint::authority = drt_config,
    )]
    pub mint: Account<'info, Mint>,

    /// CHECK: just the address that will own the holder ATA — single enclave wallet.
    pub holder: UncheckedAccount<'info>,

    #[account(
        init,
        payer = owner,
        associated_token::mint = mint,
        associated_token::authority = holder,
    )]
    pub holder_ata: Account<'info, TokenAccount>,

    pub token_program: Program<'info, Token>,
    pub associated_token_program: Program<'info, AssociatedToken>,
    pub system_program: Program<'info, System>,
    pub rent: Sysvar<'info, Rent>,
}

pub fn register_drt_handler(
    ctx: Context<RegisterDrt>,
    right_id: [u8; 16],
    code_repo_url: String,
    code_hash: [u8; 32],
    supply: u64,
) -> Result<()> {
    require!(
        code_repo_url.len() <= MAX_CODE_REPO_URL_LEN,
        DrtError::CodeRepoUrlTooLong
    );

    let now = Clock::get()?.unix_timestamp;
    let pool_key = ctx.accounts.pool.key();
    let drt_bump = ctx.bumps.drt_config;

    {
        let drt_config = &mut ctx.accounts.drt_config;
        drt_config.pool = pool_key;
        drt_config.right_id = right_id;
        drt_config.mint = ctx.accounts.mint.key();
        drt_config.supply = supply;
        drt_config.code_hash = code_hash;
        drt_config.code_repo_url = code_repo_url;
        drt_config.created_at = now;
        drt_config.bump = drt_bump;
    }

    // Mint the full supply to the holder ATA, signed by the DrtConfig PDA.
    let signer_seeds: &[&[u8]] = &[
        DRT_SEED,
        pool_key.as_ref(),
        right_id.as_ref(),
        &[drt_bump],
    ];
    let signer = &[signer_seeds];

    token::mint_to(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            MintTo {
                mint: ctx.accounts.mint.to_account_info(),
                to: ctx.accounts.holder_ata.to_account_info(),
                authority: ctx.accounts.drt_config.to_account_info(),
            },
            signer,
        ),
        supply,
    )?;

    // Permanently revoke the mint authority — supply is now structurally fixed.
    set_authority(
        CpiContext::new_with_signer(
            ctx.accounts.token_program.key(),
            SetAuthority {
                account_or_mint: ctx.accounts.mint.to_account_info(),
                current_authority: ctx.accounts.drt_config.to_account_info(),
            },
            signer,
        ),
        AuthorityType::MintTokens,
        None,
    )?;

    emit!(DrtRegistered {
        pool: pool_key,
        drt_config: ctx.accounts.drt_config.key(),
        mint: ctx.accounts.mint.key(),
        right_id,
        supply,
        code_hash,
        created_at: now,
    });

    Ok(())
}
