// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use anchor_lang::prelude::*;

#[error_code]
pub enum DrtError {
    #[msg("Caller is not authorized for this action")]
    Unauthorized,
    #[msg("code_repo_url exceeds maximum length")]
    CodeRepoUrlTooLong,
    #[msg("DRT does not belong to the supplied pool")]
    DrtPoolMismatch,
    #[msg("DRT mint mismatch")]
    DrtMintMismatch,
    #[msg("Grant does not belong to the supplied DRT config")]
    GrantDrtMismatch,
    #[msg("Pool is sealed and cannot accept new DRT registrations")]
    PoolSealed,
}
