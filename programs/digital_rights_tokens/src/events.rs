// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use anchor_lang::prelude::*;

#[event]
pub struct PoolCreated {
    pub pool: Pubkey,
    pub uuid: [u8; 16],
    pub owner: Pubkey,
    pub created_at: i64,
}

#[event]
pub struct DrtRegistered {
    pub pool: Pubkey,
    pub drt_config: Pubkey,
    pub mint: Pubkey,
    pub right_id: [u8; 16],
    pub supply: u64,
    pub code_hash: [u8; 32],
    pub created_at: i64,
}

#[event]
pub struct RightGranted {
    pub pool: Pubkey,
    pub drt_config: Pubkey,
    pub commitment: [u8; 32],
    pub granted_at: i64,
}

#[event]
pub struct RightRevoked {
    pub pool: Pubkey,
    pub drt_config: Pubkey,
    pub commitment: [u8; 32],
    pub revoked_at: i64,
}

#[event]
pub struct PoolSealed {
    pub pool: Pubkey,
    pub sealed_at: i64,
}
