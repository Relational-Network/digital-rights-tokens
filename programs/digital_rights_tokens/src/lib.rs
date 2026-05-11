// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

#![allow(unexpected_cfgs)]
#![allow(deprecated)]

pub mod error;
pub mod events;
pub mod instructions;
pub mod seeds;
pub mod state;
pub mod util;

use anchor_lang::prelude::*;

pub use error::*;
pub use events::*;
pub use instructions::*;
pub use seeds::*;
pub use state::*;
pub use util::*;

declare_id!("8N5hVnK81rWhwfhxt9LfjrbeVT83Jjgy4dKyy4q6HKjk");

#[program]
pub mod digital_rights_tokens {
    use super::*;

    /// Create a new pool. The signer becomes the immutable pool owner.
    pub fn create_pool(ctx: Context<CreatePool>, pool_id: [u8; 16]) -> Result<()> {
        instructions::create_pool::create_pool_handler(ctx, pool_id)
    }

    /// Register a Digital Right inside a pool: creates the SPL mint (PDA),
    /// mints `supply` tokens to the holder ATA, then revokes the mint authority
    /// so supply is structurally fixed forever.
    pub fn register_drt(
        ctx: Context<RegisterDrt>,
        right_id: [u8; 16],
        code_repo_url: String,
        code_hash: [u8; 32],
        supply: u64,
    ) -> Result<()> {
        instructions::register_drt::register_drt_handler(ctx, right_id, code_repo_url, code_hash, supply)
    }

    /// Burn one DRT from the holder ATA and record an on-chain Grant PDA at
    /// `["grant", commitment]`. The commitment is computed off-chain by the
    /// enclave as `sha256(analyst_id || pool_uuid || right_id)`; analyst_id is
    /// never persisted on-chain.
    pub fn grant_right(ctx: Context<GrantRight>, commitment: [u8; 32]) -> Result<()> {
        instructions::grant_right::grant_right_handler(ctx, commitment)
    }

    /// Close a Grant PDA, refunding rent to the pool owner.
    pub fn revoke_grant(ctx: Context<RevokeGrant>, commitment: [u8; 32]) -> Result<()> {
        instructions::revoke_grant::revoke_grant_handler(ctx, commitment)
    }

    /// Permanently seal a pool's DRT composition. After sealing, `register_drt`
    /// is rejected — the set of DRTs under the pool becomes immutable. Grant
    /// and revoke flows are unaffected. Attempting to seal an already-sealed
    /// pool returns `PoolSealed`.
    pub fn seal_pool(ctx: Context<SealPool>) -> Result<()> {
        instructions::seal_pool::seal_pool_handler(ctx)
    }
}
