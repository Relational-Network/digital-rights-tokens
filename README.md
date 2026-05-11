# digital_rights_tokens

On-chain Digital Rights Tokens (DRTs) for enclave-mediated code execution on Solana.

A pool owner registers a *Right* — an immutable `(code_hash, code_repo_url)` pair with a fixed token supply. Each token represents one authorized execution of that code against the pool's data inside an enclave. The enclave burns one DRT per execution and records a `Grant` PDA keyed by `sha256(analyst_id ‖ pool_uuid ‖ right_id)`. The analyst identity itself never touches the chain.

Supply is structurally fixed: `register_drt` mints the full supply to the holder ATA and then permanently revokes the mint authority. Pool composition can additionally be frozen with `seal_pool`, after which no further DRTs can be added.

## Instructions

| Instruction     | Signer            | Effect                                                                              |
| --------------- | ----------------- | ----------------------------------------------------------------------------------- |
| `create_pool`   | pool owner        | Creates a `Pool` PDA with immutable owner.                                          |
| `register_drt`  | pool owner        | Creates SPL mint, mints full supply to holder ATA, revokes mint authority.          |
| `seal_pool`     | pool owner        | Permanently locks the pool's DRT composition. Grants and revokes are unaffected.    |
| `grant_right`   | holder (enclave)  | Burns 1 DRT, opens `Grant` PDA at `["grant", commitment]`.                          |
| `revoke_grant`  | pool owner        | Closes `Grant` PDA, refunds rent to owner.                                          |

Program ID: `8N5hVnK81rWhwfhxt9LfjrbeVT83Jjgy4dKyy4q6HKjk`

## Build

```bash
anchor build
```

Toolchain is pinned to Rust 1.89.0 ([rust-toolchain.toml](rust-toolchain.toml)) and Anchor 1.0.2.

## Test

Tests are pure-Rust LiteSVM tests that load the compiled `.so` directly, so `anchor build` must run first.

```bash
anchor build
anchor test
# or a single test:
cargo test --manifest-path programs/digital_rights_tokens/Cargo.toml -- happy_path
```

## Deploy

```bash
anchor deploy --provider.cluster devnet
```

## License

AGPL-3.0-or-later. © 2026 Relational Network.
