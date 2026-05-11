// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

use solana_sha256_hasher::hashv;

/// Deterministic commitment derived from `(analyst_id, pool_uuid, right_id)`.
///
/// The same function must be used by enclaves off-chain so the resulting
/// commitment yields the same Grant PDA on-chain. analyst_id is never sent to
/// or stored on the chain — only its commitment is.
pub fn derive_commitment(
    analyst_id: &[u8; 16],
    pool_uuid: &[u8; 16],
    right_id: &[u8; 16],
) -> [u8; 32] {
    hashv(&[analyst_id, pool_uuid, right_id]).to_bytes()
}
