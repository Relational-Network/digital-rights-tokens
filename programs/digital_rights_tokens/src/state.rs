// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use anchor_lang::prelude::*;

pub const MAX_CODE_REPO_URL_LEN: usize = 200;

#[account]
pub struct Pool {
    pub uuid: [u8; 16],
    pub owner: Pubkey,
    pub created_at: i64,
    /// Once `true`, the pool's DRT composition is permanently frozen:
    /// `register_drt` is rejected and `seal_pool` itself becomes idempotent-fail.
    /// Grants and revocations are unaffected.
    pub sealed: bool,
    pub bump: u8,
}

impl Pool {
    /// 16 + 32 + 8 + 1 + 1
    pub const SIZE: usize = 16 + 32 + 8 + 1 + 1;
}

#[account]
pub struct DrtConfig {
    pub pool: Pubkey,
    pub right_id: [u8; 16],
    pub mint: Pubkey,
    pub supply: u64,
    pub code_hash: [u8; 32],
    pub code_repo_url: String,
    pub created_at: i64,
    pub bump: u8,
}

impl DrtConfig {
    /// 32 + 16 + 32 + 8 + 32 + (4 + MAX_CODE_REPO_URL_LEN) + 8 + 1
    pub const SIZE: usize = 32 + 16 + 32 + 8 + 32 + (4 + MAX_CODE_REPO_URL_LEN) + 8 + 1;
}

#[account]
pub struct Grant {
    pub drt_config: Pubkey,
    pub granted_at: i64,
    pub bump: u8,
}

impl Grant {
    /// 32 + 8 + 1
    pub const SIZE: usize = 32 + 8 + 1;
}
