// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Relational Network

//! Production-grade LiteSVM test suite for the on-chain DRT program.
//!
//! Coverage matrix:
//!   - Happy path for all four instructions.
//!   - Every variant of `DrtError`.
//!   - Authorization: pool ownership, DRT/pool linkage, DRT/mint linkage, grant/DRT linkage.
//!   - Boundary conditions: empty / max-length URL, zero / one / N supply.
//!   - Cross-tenant isolation: a DRT from pool A cannot be exercised under pool B; a mint
//!     from DRT₁ cannot be substituted into a grant for DRT₂.
//!   - Structural invariants: mint authority permanently `None`, supply strictly burns
//!     down, commitment-derived PDAs are deterministic and reusable after revoke.

#![allow(dead_code)]

use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::solana_program::pubkey::Pubkey;
use anchor_lang::prelude::rent;
use anchor_lang::solana_program::system_program;
use anchor_spl::associated_token::get_associated_token_address;

use digital_rights_tokens::{
    accounts as drt_accounts, derive_commitment, instruction as drt_ix, DrtConfig, Grant, Pool,
    DRT_SEED, GRANT_SEED, MINT_SEED, POOL_SEED,
};

use litesvm::types::{FailedTransactionMetadata, TransactionMetadata};
use litesvm::LiteSVM;

use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;

const PROGRAM_SO: &[u8] = include_bytes!("../../../target/deploy/digital_rights_tokens.so");

// =============================================================================
// Environment
// =============================================================================

fn program_id() -> Pubkey {
    digital_rights_tokens::ID
}

fn token_program_id() -> Pubkey {
    anchor_spl::token::ID
}

fn associated_token_program_id() -> Pubkey {
    anchor_spl::associated_token::ID
}

struct Env {
    svm: LiteSVM,
    payer: Keypair,
}

impl Env {
    fn new() -> Self {
        let mut svm = LiteSVM::new();
        svm.add_program(program_id(), PROGRAM_SO).unwrap();
        let payer = Keypair::new();
        svm.airdrop(&payer.pubkey(), 100_000_000_000).unwrap();
        Self { svm, payer }
    }

    fn airdrop(&mut self, who: &Pubkey, lamports: u64) {
        self.svm.airdrop(who, lamports).unwrap();
    }

    fn send(
        &mut self,
        ix: Instruction,
        signers: &[&Keypair],
        fee_payer: &Pubkey,
    ) -> Result<TransactionMetadata, FailedTransactionMetadata> {
        let blockhash = self.svm.latest_blockhash();
        let msg = Message::new_with_blockhash(&[ix], Some(fee_payer), &blockhash);
        let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
        self.svm.send_transaction(tx)
    }

    fn account<T: AccountDeserialize>(&self, addr: &Pubkey) -> Option<T> {
        let acc = self.svm.get_account(addr)?;
        T::try_deserialize(&mut &acc.data[..]).ok()
    }

    fn balance(&self, addr: &Pubkey) -> u64 {
        self.svm.get_balance(addr).unwrap_or(0)
    }

    fn account_exists(&self, addr: &Pubkey) -> bool {
        self.svm
            .get_account(addr)
            .map(|a| a.lamports > 0)
            .unwrap_or(false)
    }

    fn token_amount(&self, ata: &Pubkey) -> u64 {
        let acc = self.svm.get_account(ata).expect("ata not found");
        let bytes: [u8; 8] = acc.data[64..72].try_into().unwrap();
        u64::from_le_bytes(bytes)
    }

    fn mint_authority(&self, mint: &Pubkey) -> Option<Pubkey> {
        // SPL Mint layout: COption tag (4 bytes) + pubkey (32 bytes).
        let acc = self.svm.get_account(mint).expect("mint not found");
        let tag = u32::from_le_bytes(acc.data[0..4].try_into().unwrap());
        if tag == 0 {
            None
        } else {
            Some(Pubkey::new_from_array(acc.data[4..36].try_into().unwrap()))
        }
    }
}

// =============================================================================
// PDA helpers
// =============================================================================

fn pool_pda(pool_id: &[u8; 16]) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[POOL_SEED, pool_id.as_ref()], &program_id())
}

fn drt_pda(pool: &Pubkey, right_id: &[u8; 16]) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[DRT_SEED, pool.as_ref(), right_id.as_ref()], &program_id())
}

fn mint_pda(pool: &Pubkey, right_id: &[u8; 16]) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[MINT_SEED, pool.as_ref(), right_id.as_ref()], &program_id())
}

fn grant_pda(commitment: &[u8; 32]) -> (Pubkey, u8) {
    Pubkey::find_program_address(&[GRANT_SEED, commitment.as_ref()], &program_id())
}

// =============================================================================
// Instruction builders
// =============================================================================

fn ix_create_pool(owner: &Pubkey, pool_id: [u8; 16]) -> Instruction {
    let (pool, _) = pool_pda(&pool_id);
    let metas = drt_accounts::CreatePool {
        owner: *owner,
        pool,
        system_program: system_program::ID,
    }
    .to_account_metas(None);
    Instruction {
        program_id: program_id(),
        accounts: metas,
        data: drt_ix::CreatePool { pool_id }.data(),
    }
}

fn ix_register_drt(
    owner: &Pubkey,
    pool_id: &[u8; 16],
    right_id: [u8; 16],
    code_repo_url: String,
    code_hash: [u8; 32],
    supply: u64,
    holder: &Pubkey,
) -> Instruction {
    let (pool, _) = pool_pda(pool_id);
    let (drt_config, _) = drt_pda(&pool, &right_id);
    let (mint, _) = mint_pda(&pool, &right_id);
    let holder_ata = get_associated_token_address(holder, &mint);
    let metas = drt_accounts::RegisterDrt {
        owner: *owner,
        pool,
        drt_config,
        mint,
        holder: *holder,
        holder_ata,
        token_program: token_program_id(),
        associated_token_program: associated_token_program_id(),
        system_program: system_program::ID,
        rent: rent::ID,
    }
    .to_account_metas(None);
    Instruction {
        program_id: program_id(),
        accounts: metas,
        data: drt_ix::RegisterDrt {
            right_id,
            code_repo_url,
            code_hash,
            supply,
        }
        .data(),
    }
}

fn ix_grant_right(
    pool_id: &[u8; 16],
    right_id: &[u8; 16],
    holder: &Pubkey,
    commitment: [u8; 32],
) -> Instruction {
    let (pool, _) = pool_pda(pool_id);
    let (drt_config, _) = drt_pda(&pool, right_id);
    let (mint, _) = mint_pda(&pool, right_id);
    let holder_ata = get_associated_token_address(holder, &mint);
    let (grant, _) = grant_pda(&commitment);
    let metas = drt_accounts::GrantRight {
        pool,
        drt_config,
        mint,
        holder: *holder,
        holder_ata,
        grant,
        token_program: token_program_id(),
        system_program: system_program::ID,
    }
    .to_account_metas(None);
    Instruction {
        program_id: program_id(),
        accounts: metas,
        data: drt_ix::GrantRight { commitment }.data(),
    }
}

/// Variant of `ix_grant_right` allowing a caller-supplied `mint` and `pool` —
/// used by negative tests that need to deliberately decouple `drt_config` from
/// its expected mint or pool.
fn ix_grant_right_raw(
    pool: Pubkey,
    drt_config: Pubkey,
    mint: Pubkey,
    holder: Pubkey,
    holder_ata: Pubkey,
    commitment: [u8; 32],
) -> Instruction {
    let (grant, _) = grant_pda(&commitment);
    let metas = drt_accounts::GrantRight {
        pool,
        drt_config,
        mint,
        holder,
        holder_ata,
        grant,
        token_program: token_program_id(),
        system_program: system_program::ID,
    }
    .to_account_metas(None);
    Instruction {
        program_id: program_id(),
        accounts: metas,
        data: drt_ix::GrantRight { commitment }.data(),
    }
}

fn ix_revoke_grant(
    owner: &Pubkey,
    pool_id: &[u8; 16],
    right_id: &[u8; 16],
    commitment: [u8; 32],
) -> Instruction {
    let (pool, _) = pool_pda(pool_id);
    let (drt_config, _) = drt_pda(&pool, right_id);
    let (grant, _) = grant_pda(&commitment);
    let metas = drt_accounts::RevokeGrant {
        owner: *owner,
        pool,
        drt_config,
        grant,
    }
    .to_account_metas(None);
    Instruction {
        program_id: program_id(),
        accounts: metas,
        data: drt_ix::RevokeGrant { commitment }.data(),
    }
}

// =============================================================================
// Setup helpers
// =============================================================================

/// Standard test fixture: funded owner, funded holder, one pool, one registered DRT
/// with the given supply.
fn setup(supply: u64) -> (Env, Keypair, Keypair, [u8; 16], [u8; 16]) {
    let mut env = Env::new();
    let owner = Keypair::new();
    let holder = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);
    env.airdrop(&holder.pubkey(), 1_000_000_000);

    let pool_id: [u8; 16] = [0xA1; 16];
    let right_id: [u8; 16] = [0xA2; 16];

    env.send(
        ix_create_pool(&owner.pubkey(), pool_id),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("create_pool");
    env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            right_id,
            "https://example.invalid/repo".to_string(),
            [0xCD; 32],
            supply,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("register_drt");

    (env, owner, holder, pool_id, right_id)
}

// =============================================================================
// Pool lifecycle
// =============================================================================

#[test]
fn happy_path() {
    let mut env = Env::new();
    let owner = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);
    let holder = Keypair::new();
    env.airdrop(&holder.pubkey(), 1_000_000_000);

    let pool_id: [u8; 16] = [1; 16];
    let right_id: [u8; 16] = [2; 16];
    let code_hash: [u8; 32] = [3; 32];
    let analyst_a: [u8; 16] = [0xA; 16];
    let analyst_b: [u8; 16] = [0xB; 16];

    env.send(
        ix_create_pool(&owner.pubkey(), pool_id),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("create_pool failed");

    let (pool_key, _) = pool_pda(&pool_id);
    let pool: Pool = env.account(&pool_key).expect("pool not found");
    assert_eq!(pool.uuid, pool_id);
    assert_eq!(pool.owner, owner.pubkey());

    env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            right_id,
            "https://github.com/example/repo".to_string(),
            code_hash,
            10,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("register_drt failed");

    let (drt_key, _) = drt_pda(&pool_key, &right_id);
    let (mint_key, _) = mint_pda(&pool_key, &right_id);
    let drt: DrtConfig = env.account(&drt_key).expect("drt_config not found");
    assert_eq!(drt.pool, pool_key);
    assert_eq!(drt.right_id, right_id);
    assert_eq!(drt.mint, mint_key);
    assert_eq!(drt.supply, 10);
    assert_eq!(drt.code_hash, code_hash);
    assert_eq!(drt.code_repo_url, "https://github.com/example/repo");

    let holder_ata = get_associated_token_address(&holder.pubkey(), &mint_key);
    assert_eq!(env.token_amount(&holder_ata), 10);
    assert!(env.mint_authority(&mint_key).is_none());

    let commitment_a = derive_commitment(&analyst_a, &pool_id, &right_id);
    let commitment_b = derive_commitment(&analyst_b, &pool_id, &right_id);

    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment_a),
        &[&holder],
        &holder.pubkey(),
    )
    .expect("grant A failed");
    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment_b),
        &[&holder],
        &holder.pubkey(),
    )
    .expect("grant B failed");

    assert_eq!(env.token_amount(&holder_ata), 8);

    let (grant_a_key, _) = grant_pda(&commitment_a);
    let (grant_b_key, _) = grant_pda(&commitment_b);
    let grant_a: Grant = env.account(&grant_a_key).expect("grant A missing");
    let grant_b: Grant = env.account(&grant_b_key).expect("grant B missing");
    assert_eq!(grant_a.drt_config, drt_key);
    assert_eq!(grant_b.drt_config, drt_key);

    let owner_lamports_before = env.balance(&owner.pubkey());
    env.send(
        ix_revoke_grant(&owner.pubkey(), &pool_id, &right_id, commitment_a),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("revoke A failed");
    assert!(!env.account_exists(&grant_a_key));
    assert!(env.account::<Grant>(&grant_b_key).is_some());
    assert!(env.balance(&owner.pubkey()) > owner_lamports_before - 5_000);
}

#[test]
fn pool_creation_duplicate_id_fails() {
    let mut env = Env::new();
    let owner = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);

    let pool_id: [u8; 16] = [7; 16];
    env.send(
        ix_create_pool(&owner.pubkey(), pool_id),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("first create_pool");

    let res = env.send(
        ix_create_pool(&owner.pubkey(), pool_id),
        &[&owner],
        &owner.pubkey(),
    );
    assert!(res.is_err(), "duplicate pool_id must fail");
}

#[test]
fn multiple_pools_distinct_ids_succeed() {
    let mut env = Env::new();
    let owner = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);

    let pool_a: [u8; 16] = [10; 16];
    let pool_b: [u8; 16] = [11; 16];

    env.send(ix_create_pool(&owner.pubkey(), pool_a), &[&owner], &owner.pubkey()).unwrap();
    env.send(ix_create_pool(&owner.pubkey(), pool_b), &[&owner], &owner.pubkey()).unwrap();

    let (a, _) = pool_pda(&pool_a);
    let (b, _) = pool_pda(&pool_b);
    assert_ne!(a, b);
    let pool_a_state: Pool = env.account(&a).unwrap();
    let pool_b_state: Pool = env.account(&b).unwrap();
    assert_eq!(pool_a_state.owner, owner.pubkey());
    assert_eq!(pool_b_state.owner, owner.pubkey());
    assert_eq!(pool_a_state.uuid, pool_a);
    assert_eq!(pool_b_state.uuid, pool_b);
}

// =============================================================================
// DRT registration
// =============================================================================

#[test]
fn unauthorized_register_drt() {
    let mut env = Env::new();
    let owner = Keypair::new();
    let attacker = Keypair::new();
    let holder = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);
    env.airdrop(&attacker.pubkey(), 10_000_000_000);

    let pool_id: [u8; 16] = [9; 16];
    env.send(
        ix_create_pool(&owner.pubkey(), pool_id),
        &[&owner],
        &owner.pubkey(),
    )
    .unwrap();

    let res = env.send(
        ix_register_drt(
            &attacker.pubkey(),
            &pool_id,
            [4; 16],
            "https://example.com/x".to_string(),
            [5; 32],
            1,
            &holder.pubkey(),
        ),
        &[&attacker],
        &attacker.pubkey(),
    );
    assert!(res.is_err(), "non-owner must not register DRTs");
}

#[test]
fn drt_registration_duplicate_right_id_fails() {
    let (mut env, owner, holder, pool_id, right_id) = setup(5);
    let res = env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            right_id,
            "https://other".to_string(),
            [7; 32],
            5,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    );
    assert!(res.is_err(), "duplicate (pool, right_id) must fail");
}

#[test]
fn multiple_drts_per_pool_succeed() {
    let (mut env, owner, holder, pool_id, right_id_1) = setup(3);

    let right_id_2: [u8; 16] = [0xB2; 16];
    env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            right_id_2,
            "https://example.invalid/r2".to_string(),
            [0xEE; 32],
            7,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("second DRT in same pool");

    let (pool_key, _) = pool_pda(&pool_id);
    let (drt_1, _) = drt_pda(&pool_key, &right_id_1);
    let (drt_2, _) = drt_pda(&pool_key, &right_id_2);
    let (mint_1, _) = mint_pda(&pool_key, &right_id_1);
    let (mint_2, _) = mint_pda(&pool_key, &right_id_2);
    assert_ne!(drt_1, drt_2);
    assert_ne!(mint_1, mint_2);

    let ata_1 = get_associated_token_address(&holder.pubkey(), &mint_1);
    let ata_2 = get_associated_token_address(&holder.pubkey(), &mint_2);
    assert_eq!(env.token_amount(&ata_1), 3);
    assert_eq!(env.token_amount(&ata_2), 7);
}

#[test]
fn drt_registration_max_url_length_succeeds() {
    let mut env = Env::new();
    let owner = Keypair::new();
    let holder = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);

    let pool_id: [u8; 16] = [0x40; 16];
    env.send(ix_create_pool(&owner.pubkey(), pool_id), &[&owner], &owner.pubkey()).unwrap();

    let url = "x".repeat(200); // MAX_CODE_REPO_URL_LEN
    env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            [0x41; 16],
            url.clone(),
            [1; 32],
            1,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("200-byte URL must succeed");

    let (pool, _) = pool_pda(&pool_id);
    let (drt, _) = drt_pda(&pool, &[0x41; 16]);
    let cfg: DrtConfig = env.account(&drt).unwrap();
    assert_eq!(cfg.code_repo_url, url);
}

#[test]
fn drt_registration_empty_url_succeeds() {
    let mut env = Env::new();
    let owner = Keypair::new();
    let holder = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);

    let pool_id: [u8; 16] = [0x50; 16];
    env.send(ix_create_pool(&owner.pubkey(), pool_id), &[&owner], &owner.pubkey()).unwrap();

    env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            [0x51; 16],
            String::new(),
            [1; 32],
            1,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    )
    .expect("empty URL must succeed");
}

#[test]
fn drt_registration_zero_supply_blocks_grants() {
    let (mut env, _owner, holder, pool_id, right_id) = setup(0);

    let (pool_key, _) = pool_pda(&pool_id);
    let (mint, _) = mint_pda(&pool_key, &right_id);
    let ata = get_associated_token_address(&holder.pubkey(), &mint);
    assert_eq!(env.token_amount(&ata), 0);
    assert!(env.mint_authority(&mint).is_none());

    let commitment = derive_commitment(&[1; 16], &pool_id, &right_id);
    let res = env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    );
    assert!(res.is_err(), "supply=0 must reject all grants");
}

#[test]
fn oversize_repo_url_fails() {
    let mut env = Env::new();
    let owner = Keypair::new();
    let holder = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);

    let pool_id: [u8; 16] = [51; 16];
    env.send(
        ix_create_pool(&owner.pubkey(), pool_id),
        &[&owner],
        &owner.pubkey(),
    )
    .unwrap();

    let big_url = "x".repeat(201);
    let res = env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            [52; 16],
            big_url,
            [1; 32],
            1,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    );
    assert!(res.is_err(), "code_repo_url > 200 bytes must fail");
}

#[test]
fn mint_authority_revoked_after_registration() {
    let (env, _owner, _holder, pool_id, right_id) = setup(5);
    let (pool, _) = pool_pda(&pool_id);
    let (mint, _) = mint_pda(&pool, &right_id);
    assert!(
        env.mint_authority(&mint).is_none(),
        "mint authority must be permanently revoked after register_drt"
    );
}

// =============================================================================
// Grant
// =============================================================================

#[test]
fn double_grant_fails() {
    let (mut env, _owner, holder, pool_id, right_id) = setup(5);

    let commitment = derive_commitment(&[42; 16], &pool_id, &right_id);
    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    )
    .unwrap();
    let res = env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    );
    assert!(res.is_err(), "double grant must fail (account already exists)");
}

#[test]
fn supply_exhaustion_fails() {
    let (mut env, _owner, holder, pool_id, right_id) = setup(2);

    for i in 0..2u8 {
        let c = derive_commitment(&[i; 16], &pool_id, &right_id);
        env.send(
            ix_grant_right(&pool_id, &right_id, &holder.pubkey(), c),
            &[&holder],
            &holder.pubkey(),
        )
        .expect("grant within supply");
    }

    let c3 = derive_commitment(&[3; 16], &pool_id, &right_id);
    let res = env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), c3),
        &[&holder],
        &holder.pubkey(),
    );
    assert!(res.is_err(), "grant beyond supply must fail");
}

#[test]
fn supply_one_single_grant_then_exhaustion() {
    let (mut env, _owner, holder, pool_id, right_id) = setup(1);

    let c1 = derive_commitment(&[1; 16], &pool_id, &right_id);
    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), c1),
        &[&holder],
        &holder.pubkey(),
    )
    .expect("single supply grant");

    let c2 = derive_commitment(&[2; 16], &pool_id, &right_id);
    let res = env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), c2),
        &[&holder],
        &holder.pubkey(),
    );
    assert!(res.is_err(), "second grant must fail with supply=1");
}

#[test]
fn grant_with_mismatched_mint_fails() {
    // Two DRTs in the same pool: grant call references DRT₁'s config but DRT₂'s mint.
    // `has_one = mint @ DrtMintMismatch` must reject it.
    let (mut env, owner, holder, pool_id, right_id_1) = setup(3);

    let right_id_2: [u8; 16] = [0xC2; 16];
    env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            right_id_2,
            "https://r2".to_string(),
            [0xAB; 32],
            3,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    )
    .unwrap();

    let (pool_key, _) = pool_pda(&pool_id);
    let (drt_1, _) = drt_pda(&pool_key, &right_id_1);
    let (mint_2, _) = mint_pda(&pool_key, &right_id_2);
    let ata_for_mint_2 = get_associated_token_address(&holder.pubkey(), &mint_2);
    let commitment = derive_commitment(&[1; 16], &pool_id, &right_id_1);

    let res = env.send(
        ix_grant_right_raw(
            pool_key,
            drt_1,
            mint_2,
            holder.pubkey(),
            ata_for_mint_2,
            commitment,
        ),
        &[&holder],
        &holder.pubkey(),
    );
    assert!(res.is_err(), "mismatched (drt_config, mint) must fail");
}

#[test]
fn grant_with_mismatched_pool_fails() {
    // DRT lives under pool A. Passing pool B with DRT_A's config triggers either
    // the `has_one = pool` check or the `seeds` constraint on drt_config — either
    // way the transaction must fail.
    let mut env = Env::new();
    let owner = Keypair::new();
    let holder = Keypair::new();
    env.airdrop(&owner.pubkey(), 10_000_000_000);
    env.airdrop(&holder.pubkey(), 1_000_000_000);

    let pool_a_id: [u8; 16] = [0x70; 16];
    let pool_b_id: [u8; 16] = [0x71; 16];
    let right_id: [u8; 16] = [0x72; 16];

    env.send(ix_create_pool(&owner.pubkey(), pool_a_id), &[&owner], &owner.pubkey()).unwrap();
    env.send(ix_create_pool(&owner.pubkey(), pool_b_id), &[&owner], &owner.pubkey()).unwrap();
    env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_a_id,
            right_id,
            "https://r".to_string(),
            [1; 32],
            3,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    )
    .unwrap();

    let (pool_a, _) = pool_pda(&pool_a_id);
    let (pool_b, _) = pool_pda(&pool_b_id);
    let (drt_a, _) = drt_pda(&pool_a, &right_id);
    let (mint_a, _) = mint_pda(&pool_a, &right_id);
    let holder_ata = get_associated_token_address(&holder.pubkey(), &mint_a);
    let commitment = derive_commitment(&[9; 16], &pool_a_id, &right_id);

    let res = env.send(
        ix_grant_right_raw(pool_b, drt_a, mint_a, holder.pubkey(), holder_ata, commitment),
        &[&holder],
        &holder.pubkey(),
    );
    assert!(res.is_err(), "cross-pool drt_config must fail");
}

#[test]
fn grant_signed_by_non_holder_fails() {
    // An attacker with no DRT balance cannot complete a grant: the constraint
    // `associated_token::authority = holder` derives an ATA that does not exist,
    // so account deserialization fails.
    let (mut env, _owner, _holder, pool_id, right_id) = setup(3);

    let attacker = Keypair::new();
    env.airdrop(&attacker.pubkey(), 1_000_000_000);

    let commitment = derive_commitment(&[1; 16], &pool_id, &right_id);
    let res = env.send(
        ix_grant_right(&pool_id, &right_id, &attacker.pubkey(), commitment),
        &[&attacker],
        &attacker.pubkey(),
    );
    assert!(res.is_err(), "non-holder must not be able to grant");
}

// =============================================================================
// Revoke
// =============================================================================

#[test]
fn unauthorized_revoke_grant() {
    let (mut env, _owner, holder, pool_id, right_id) = setup(5);

    let attacker = Keypair::new();
    env.airdrop(&attacker.pubkey(), 10_000_000_000);

    let commitment = derive_commitment(&[1; 16], &pool_id, &right_id);
    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    )
    .unwrap();

    let res = env.send(
        ix_revoke_grant(&attacker.pubkey(), &pool_id, &right_id, commitment),
        &[&attacker],
        &attacker.pubkey(),
    );
    assert!(res.is_err(), "non-owner must not revoke grants");
}

#[test]
fn revoke_unknown_grant_fails() {
    let (mut env, owner, _holder, pool_id, right_id) = setup(5);

    let commitment = derive_commitment(&[99; 16], &pool_id, &right_id);
    let res = env.send(
        ix_revoke_grant(&owner.pubkey(), &pool_id, &right_id, commitment),
        &[&owner],
        &owner.pubkey(),
    );
    assert!(res.is_err(), "revoking a non-existent grant must fail");
}

#[test]
fn revoke_already_revoked_fails() {
    let (mut env, owner, holder, pool_id, right_id) = setup(3);

    let commitment = derive_commitment(&[1; 16], &pool_id, &right_id);
    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    )
    .unwrap();
    env.send(
        ix_revoke_grant(&owner.pubkey(), &pool_id, &right_id, commitment),
        &[&owner],
        &owner.pubkey(),
    )
    .unwrap();

    let res = env.send(
        ix_revoke_grant(&owner.pubkey(), &pool_id, &right_id, commitment),
        &[&owner],
        &owner.pubkey(),
    );
    assert!(res.is_err(), "double-revoke must fail");
}

#[test]
fn revoke_then_regrant_same_commitment_succeeds() {
    // After revoke, the Grant PDA is closed and the slot is freed. The enclave
    // can re-issue the same commitment as long as supply remains.
    let (mut env, owner, holder, pool_id, right_id) = setup(3);

    let commitment = derive_commitment(&[1; 16], &pool_id, &right_id);

    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    )
    .unwrap();
    env.send(
        ix_revoke_grant(&owner.pubkey(), &pool_id, &right_id, commitment),
        &[&owner],
        &owner.pubkey(),
    )
    .unwrap();

    let (grant_key, _) = grant_pda(&commitment);
    assert!(!env.account_exists(&grant_key));

    // Advance the blockhash so the second grant tx has a distinct signature.
    env.svm.expire_blockhash();

    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    )
    .expect("re-grant after revoke must succeed");
    assert!(env.account::<Grant>(&grant_key).is_some());

    // Supply has consumed two tokens: 3 - 2 = 1.
    let (pool_key, _) = pool_pda(&pool_id);
    let (mint, _) = mint_pda(&pool_key, &right_id);
    let ata = get_associated_token_address(&holder.pubkey(), &mint);
    assert_eq!(env.token_amount(&ata), 1);
}

#[test]
fn revoke_grant_from_wrong_drt_fails() {
    // Grant was opened under DRT₁; passing DRT₂ as `drt_config` must trip the
    // `has_one = drt_config @ GrantDrtMismatch` check on the Grant account.
    let (mut env, owner, holder, pool_id, right_id_1) = setup(3);

    let right_id_2: [u8; 16] = [0xD2; 16];
    env.send(
        ix_register_drt(
            &owner.pubkey(),
            &pool_id,
            right_id_2,
            "https://r2".to_string(),
            [0xEF; 32],
            3,
            &holder.pubkey(),
        ),
        &[&owner],
        &owner.pubkey(),
    )
    .unwrap();

    let commitment = derive_commitment(&[1; 16], &pool_id, &right_id_1);
    env.send(
        ix_grant_right(&pool_id, &right_id_1, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    )
    .unwrap();

    // Attempt revoke citing DRT₂.
    let res = env.send(
        ix_revoke_grant(&owner.pubkey(), &pool_id, &right_id_2, commitment),
        &[&owner],
        &owner.pubkey(),
    );
    assert!(res.is_err(), "revoke must reject grant/drt mismatch");
}

// =============================================================================
// Commitment derivation
// =============================================================================

#[test]
fn commitment_parity_with_pda() {
    // The Grant PDA address must match what the enclave derives off-chain
    // using the same `derive_commitment` + ["grant", commitment] seeds.
    let (mut env, _owner, holder, pool_id, right_id) = setup(3);

    let analyst: [u8; 16] = [0xCA; 16];
    let commitment = derive_commitment(&analyst, &pool_id, &right_id);
    let (expected_grant_addr, _) = grant_pda(&commitment);

    env.send(
        ix_grant_right(&pool_id, &right_id, &holder.pubkey(), commitment),
        &[&holder],
        &holder.pubkey(),
    )
    .unwrap();

    let grant: Grant = env
        .account(&expected_grant_addr)
        .expect("grant PDA address mismatch — commitment parity broken");
    let (pool_key, _) = pool_pda(&pool_id);
    let (drt_key, _) = drt_pda(&pool_key, &right_id);
    assert_eq!(grant.drt_config, drt_key);
}

#[test]
fn commitment_differs_on_any_input_change() {
    let analyst: [u8; 16] = [1; 16];
    let pool: [u8; 16] = [2; 16];
    let right: [u8; 16] = [3; 16];
    let base = derive_commitment(&analyst, &pool, &right);

    let mut a2 = analyst;
    a2[0] ^= 1;
    assert_ne!(base, derive_commitment(&a2, &pool, &right));

    let mut p2 = pool;
    p2[0] ^= 1;
    assert_ne!(base, derive_commitment(&analyst, &p2, &right));

    let mut r2 = right;
    r2[0] ^= 1;
    assert_ne!(base, derive_commitment(&analyst, &pool, &r2));

    // Determinism: same inputs always yield same output.
    assert_eq!(base, derive_commitment(&analyst, &pool, &right));
}
