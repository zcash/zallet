# References

This page lists every external source the engineering guide cites. A page
cites a source by linking to its entry here, or, for a specific section of a
specification or a specific line of code, directly to the source in the form
given in [Conventions](conventions.md#citations).

## Revisions

| Source | Revision |
|---|---|
| Zallet | [`60175376b95cbab0cb833b6d3258b236aba390c8`](https://github.com/zcash/zallet/tree/60175376b95cbab0cb833b6d3258b236aba390c8) (`main`, four commits after release `v0.1.0-beta.5`) |
| `zcashd` | [`558f686599586f55def3db86955d74d3be44605e`](https://github.com/zcash/zcash/tree/558f686599586f55def3db86955d74d3be44605e) |
| ZIPs and protocol specification | [`zcash/zips`](https://github.com/zcash/zips) at `6778cba`, read on 2026-12-17 |
| Integration tests | [`zcash/integration-tests`](https://github.com/zcash/integration-tests) at `91b3dca71` |
| Dependencies | The versions in `Cargo.lock` and `backends/zebra/Cargo.lock` at the Zallet revision; see [Crates](#crates) |

## Standards and methods

### BCP 14

Bradner, S., "Key words for use in RFCs to Indicate Requirement Levels",
[RFC 2119](https://www.rfc-editor.org/rfc/rfc2119), and Leiba, B., "Ambiguity
of Uppercase vs Lowercase in RFC 2119 Key Words",
[RFC 8174](https://www.rfc-editor.org/rfc/rfc8174).

### ZIP 0

Hopwood, D-E., et al., "ZIP Process",
[ZIP 0](https://zips.z.cash/zip-0000). The style of this guide follows the
conventions that ZIP 0 sets for ZIPs.

### Protocol specification

Hopwood, D-E., Bowe, S., Hornby, T., Wilcox, N., "Zcash Protocol
Specification", [protocol.pdf](https://zips.z.cash/protocol/protocol.pdf).
The guide cites a section by its title and by its label in the source
`protocol/protocol.tex`, because section numbers differ between the rendered
variants.

### UML

Object Management Group, "Unified Modeling Language", version 2.5.1,
[formal/2017-12-05](https://www.omg.org/spec/UML/2.5.1).

### C4

Brown, S., "The C4 model for visualising software architecture",
[c4model.com](https://c4model.com/).

### arc42

Starke, G., Hruschka, P., "arc42 architecture documentation template",
[arc42.org](https://arc42.org/overview).

### Architecture decision records

Nygard, M., "Documenting Architecture Decisions", 2011,
[cognitect.com](https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions).

### PlantUML

[plantuml.com](https://plantuml.com/). Diagrams are rendered with version
1.2026.7 and the C4-PlantUML library bundled with it.

### BIP 32

Wuille, P., "Hierarchical Deterministic Wallets",
[BIP 32](https://github.com/bitcoin/bips/blob/master/bip-0032.mediawiki).

### BIP 39

Palatinus, M., et al., "Mnemonic code for generating deterministic keys",
[BIP 39](https://github.com/bitcoin/bips/blob/master/bip-0039.mediawiki).

### BIP 44

Palatinus, M., Rusnak, P., "Multi-Account Hierarchy for Deterministic
Wallets",
[BIP 44](https://github.com/bitcoin/bips/blob/master/bip-0044.mediawiki).

### SLIP 44

"Registered coin types for BIP-0044",
[SLIP 44](https://github.com/satoshilabs/slips/blob/master/slip-0044.md).

### age

"age: a simple, modern and secure file encryption tool, format and library",
[age-encryption.org/v1](https://age-encryption.org/v1).

### JSON-RPC

"JSON-RPC 2.0 Specification",
[jsonrpc.org](https://www.jsonrpc.org/specification).

## Software

### zcashd

The Electric Coin Company's former full node and wallet,
[zcash/zcash](https://github.com/zcash/zcash). The guide compares Zallet with
the wallet at the revision above.

### Zebra

The Zcash Foundation's full node,
[ZcashFoundation/zebra](https://github.com/ZcashFoundation/zebra).

### Integration tests

The stack-level test suite for `zebrad` and Zallet,
[zcash/integration-tests](https://github.com/zcash/integration-tests).

### librustzcash

The Rust crates that implement the Zcash protocol and wallet logic,
[zcash/librustzcash](https://github.com/zcash/librustzcash).

## Crates

The version is the one locked at the Zallet revision. Where the root and the
Zebra backend lockfiles differ, both are shown.

| Crate | Version | Role in Zallet |
|---|---|---|
| <a id="zcash_client_backend"></a>[`zcash_client_backend`](https://docs.rs/crate/zcash_client_backend/0.26.0) | 0.26.0 | Wallet logic independent of storage: scanning, proposals, transaction creation, the data-access traits. |
| <a id="zcash_client_sqlite"></a>[`zcash_client_sqlite`](https://docs.rs/crate/zcash_client_sqlite/0.24.0) | 0.24.0 | SQLite implementation of the wallet data-access traits; owns the wallet schema. |
| <a id="zcash_keys"></a>[`zcash_keys`](https://docs.rs/crate/zcash_keys/0.18.1) | 0.18.1 | Key and address types: unified keys, unified addresses, encodings. |
| <a id="zcash_primitives"></a>[`zcash_primitives`](https://docs.rs/crate/zcash_primitives/0.32.1) | 0.32.1 | Transaction types, builders and consensus-level primitives. |
| <a id="zcash_protocol"></a>[`zcash_protocol`](https://docs.rs/crate/zcash_protocol/0.12.1) | 0.12.1 | Consensus parameters, network upgrades, value and memo types. |
| <a id="zcash_transparent"></a>[`zcash_transparent`](https://docs.rs/crate/zcash_transparent/0.13.1) | 0.13.1 | Transparent addresses, keys, inputs and outputs. |
| <a id="zcash_address"></a>[`zcash_address`](https://docs.rs/crate/zcash_address/0.15.1) | 0.15.1 | Parsing and encoding of every address kind. |
| <a id="zcash_proofs"></a>[`zcash_proofs`](https://docs.rs/crate/zcash_proofs/0.32.0) | 0.32.0 | Proving and verifying keys for the Sapling circuits. |
| <a id="zcash_script"></a>[`zcash_script`](https://docs.rs/crate/zcash_script/0.7.1) | 0.7.1 | Transparent script interpretation and decoding. |
| <a id="zcash_note_encryption"></a>[`zcash_note_encryption`](https://docs.rs/crate/zcash_note_encryption/0.5.1) | 0.5.1 | Note encryption shared by the shielded protocols. |
| <a id="zcash_encoding"></a>[`zcash_encoding`](https://docs.rs/crate/zcash_encoding/0.6.0) | 0.6.0 (root); 0.5.1, 0.6.0 (Zebra backend) | Binary encoding helpers. |
| <a id="zip32"></a>[`zip32`](https://docs.rs/crate/zip32/0.3.0) | 0.3.0 | Hierarchical deterministic key derivation types. |
| <a id="zip321"></a>[`zip321`](https://docs.rs/crate/zip321/0.11.0) | 0.11.0 | Payment request parsing and encoding. |
| <a id="orchard"></a>[`orchard`](https://docs.rs/crate/orchard/0.17.0) | 0.17.0 | The Orchard and Ironwood shielded protocols. |
| <a id="sapling-crypto"></a>[`sapling-crypto`](https://docs.rs/crate/sapling-crypto/0.10.0) | 0.10.0 | The Sapling shielded protocol. |
| <a id="pczt"></a>[`pczt`](https://docs.rs/crate/pczt/0.11.0) | 0.11.0 | Partially created Zcash transactions and their roles. |
| <a id="shardtree"></a>[`shardtree`](https://docs.rs/crate/shardtree/0.8.2) | 0.8.2 | Sharded incremental Merkle tree with checkpoints. |
| <a id="incrementalmerkletree"></a>[`incrementalmerkletree`](https://docs.rs/crate/incrementalmerkletree/0.9.2) | 0.9.2 | Incremental Merkle tree primitives. |
| <a id="zewif"></a>[`zewif`](https://docs.rs/crate/zewif/1.0.0-rc.3) | 1.0.0-rc.3 | The Zcash wallet interchange format. |
| <a id="zewif-zcashd"></a>[`zewif-zcashd`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9) | 0.1.0-rc.9 | Parser for the zcashd wallet.dat format, producing the interchange format; also reconstructs the mnemonic phrase of a wallet from before zcashd 4.7.0 and decides which accounts the document holds. |
| <a id="zebra-chain"></a>[`zebra-chain`](https://docs.rs/crate/zebra-chain/20.0.0) | 20.0.0 (Zebra backend lockfile only) | Zebra's chain data types and network parameters. |
| <a id="zebra-state"></a>[`zebra-state`](https://docs.rs/crate/zebra-state/22.0.0) | 22.0.0 (Zebra backend lockfile only) | Zebra's state service; Zallet reads it as a secondary. |
| <a id="zebra-rpc"></a>[`zebra-rpc`](https://docs.rs/crate/zebra-rpc/25.0.0) | 25.0.0 (Zebra backend lockfile only) | Zebra's JSON-RPC types and indexer interface. |
| <a id="zebra-network"></a>[`zebra-network`](https://docs.rs/crate/zebra-network/21.0.0) | 21.0.0 (Zebra backend lockfile only) | Zebra's peer-to-peer networking and its configuration; cited for the node options that replace zcashd ones. |
| <a id="bip0039"></a>[`bip0039`](https://docs.rs/crate/bip0039/0.14.2) | 0.14.2 | Mnemonic phrase generation and seed derivation. |
| <a id="secrecy"></a>[`secrecy`](https://docs.rs/crate/secrecy/0.8.0) | 0.8.0 (direct dependency; 0.10.3 is also resolved transitively) | Wrapper types that zeroize secret values on drop. |
| <a id="age-crate"></a>[`age`](https://docs.rs/crate/age/0.12.1) | 0.12.1 | File encryption used for key material at rest. |
| <a id="schemerz"></a>[`schemerz`](https://docs.rs/crate/schemerz/0.3.0) | 0.3.0 | Database migration ordering by dependency graph. |
| <a id="jsonrpsee"></a>[`jsonrpsee`](https://docs.rs/crate/jsonrpsee/0.24.11) | 0.24.11 | JSON-RPC server and client framework. |
| <a id="abscissa_core"></a>[`abscissa_core`](https://docs.rs/crate/abscissa_core/0.9.0) | 0.9.0 | Application framework: commands, configuration, lifecycle. |
| <a id="rusqlite"></a>[`rusqlite`](https://docs.rs/crate/rusqlite/0.37.0) | 0.37.0 | SQLite bindings. |
| <a id="tokio"></a>[`tokio`](https://docs.rs/crate/tokio/1.52.3) | 1.52.3 | Asynchronous runtime. |
| <a id="zebra-consensus"></a>[`zebra-consensus`](https://docs.rs/crate/zebra-consensus/24.0.0) | 24.0.0 | Zebra consensus and relay constants; cited for limits a node applies. |
| <a id="jsonrpsee-server"></a>[`jsonrpsee-server`](https://docs.rs/crate/jsonrpsee-server/0.24.11) | 0.24.11 | JSON-RPC server transport behind the Zallet RPC listener. |
| <a id="jsonrpsee-http-client"></a>[`jsonrpsee-http-client`](https://docs.rs/crate/jsonrpsee-http-client/0.24.11) | 0.24.11 | HTTP client used by `zallet rpc`. |
| <a id="tower"></a>[`tower`](https://docs.rs/crate/tower/0.4.13) | 0.4.13 | Service middleware layer of the RPC server. |
| <a id="hyper"></a>[`hyper`](https://docs.rs/crate/hyper/1.10.1) | 1.10.1 | HTTP implementation under the RPC server. |
| <a id="tracing-subscriber"></a>[`tracing-subscriber`](https://docs.rs/crate/tracing-subscriber/0.3.23) | 0.3.23 | Log formatting and filtering. |
| <a id="console-subscriber"></a>[`console-subscriber`](https://docs.rs/crate/console-subscriber/0.5.0) | 0.5.0 | Telemetry server of a `tokio-console` build. |
| <a id="clap_builder"></a>[`clap_builder`](https://docs.rs/crate/clap_builder/4.6.0) | 4.6.0 | Command-line argument parsing. |
| <a id="fmutex"></a>[`fmutex`](https://docs.rs/crate/fmutex/0.3.0) | 0.3.0 | File lock on the data directory. |
| <a id="libsqlite3-sys"></a>[`libsqlite3-sys`](https://docs.rs/crate/libsqlite3-sys/0.35.0) | 0.35.0 | Bundled SQLite library. |
| <a id="rust-embed"></a>[`rust-embed`](https://docs.rs/crate/rust-embed/8.11.0) | 8.11.0 | Embeds static assets in the binary. |
| <a id="tempfile"></a>[`tempfile`](https://docs.rs/crate/tempfile/3.27.0) | 3.27.0 | Temporary files and directories. |

## Zcash Improvement Proposals

Title and status are as recorded in each proposal at the ZIPs revision above.
A status can change after that revision.

| ZIP | Title | Status |
|---|---|---|
| [ZIP 0](https://zips.z.cash/zip-0000) | ZIP Process | Active |
| <a id="zip-1"></a>[ZIP 1](https://zips.z.cash/zip-0001) | Network Upgrade Policy and Scheduling | Reserved |
| <a id="zip-2"></a>[ZIP 2](https://zips.z.cash/zip-0002) | Design Considerations for Network Upgrades | Reserved |
| <a id="zip-32"></a>[ZIP 32](https://zips.z.cash/zip-0032) | Shielded Hierarchical Deterministic Wallets | Final |
| <a id="zip-48"></a>[ZIP 48](https://zips.z.cash/zip-0048) | Transparent Multisig Wallets | Draft |
| <a id="zip-68"></a>[ZIP 68](https://zips.z.cash/zip-0068) | Relative lock-time using consensus-enforced sequence numbers | Draft |
| <a id="zip-76"></a>[ZIP 76](https://zips.z.cash/zip-0076) | Transaction Signature Validation before Overwinter | Reserved |
| <a id="zip-112"></a>[ZIP 112](https://zips.z.cash/zip-0112) | CHECKSEQUENCEVERIFY | Draft |
| <a id="zip-113"></a>[ZIP 113](https://zips.z.cash/zip-0113) | Median Time Past as endpoint for lock-time calculations | Draft |
| <a id="zip-129"></a>[ZIP 129](https://zips.z.cash/zip-0129) | Zcash Transparent Multisig Setup | Reserved |
| <a id="zip-143"></a>[ZIP 143](https://zips.z.cash/zip-0143) | Transaction Signature Validation for Overwinter | Final |
| <a id="zip-155"></a>[ZIP 155](https://zips.z.cash/zip-0155) | addrv2 message | Proposed |
| <a id="zip-173"></a>[ZIP 173](https://zips.z.cash/zip-0173) | Bech32 Format | Final |
| <a id="zip-200"></a>[ZIP 200](https://zips.z.cash/zip-0200) | Network Upgrade Mechanism | Final |
| <a id="zip-201"></a>[ZIP 201](https://zips.z.cash/zip-0201) | Network Peer Management for Overwinter | Final |
| <a id="zip-202"></a>[ZIP 202](https://zips.z.cash/zip-0202) | Version 3 Transaction Format for Overwinter | Final |
| <a id="zip-203"></a>[ZIP 203](https://zips.z.cash/zip-0203) | Transaction Expiry | Final |
| <a id="zip-204"></a>[ZIP 204](https://zips.z.cash/zip-0204) | Zcash P2P Network Protocol | Draft |
| <a id="zip-205"></a>[ZIP 205](https://zips.z.cash/zip-0205) | Deployment of the Sapling Network Upgrade | Final |
| <a id="zip-206"></a>[ZIP 206](https://zips.z.cash/zip-0206) | Deployment of the Blossom Network Upgrade | Final |
| <a id="zip-207"></a>[ZIP 207](https://zips.z.cash/zip-0207) | Funding Streams | [Revision 0: Canopy, Revision 1: NU6, Revision 2: NU7] Final |
| <a id="zip-208"></a>[ZIP 208](https://zips.z.cash/zip-0208) | Shorter Block Target Spacing | Final |
| <a id="zip-209"></a>[ZIP 209](https://zips.z.cash/zip-0209) | Prohibit Out-of-Range Chain Value Pool Balances | Final |
| <a id="zip-210"></a>[ZIP 210](https://zips.z.cash/zip-0210) | Sapling Anchor Deduplication within Transactions | Withdrawn |
| <a id="zip-211"></a>[ZIP 211](https://zips.z.cash/zip-0211) | Disabling Addition of New Value to the Sprout Chain Value Pool | Final |
| <a id="zip-212"></a>[ZIP 212](https://zips.z.cash/zip-0212) | Allow Recipient to Derive Ephemeral Secret from Note Plaintext | Final |
| <a id="zip-213"></a>[ZIP 213](https://zips.z.cash/zip-0213) | Shielded Coinbase | Final |
| <a id="zip-214"></a>[ZIP 214](https://zips.z.cash/zip-0214) | Consensus rules for a Zcash Development Fund | [Revision 0: Canopy, Revision 1: NU6, Revision 2: NU6.1, Revision 3: NU7] Final |
| <a id="zip-215"></a>[ZIP 215](https://zips.z.cash/zip-0215) | Explicitly Defining and Modifying Ed25519 Validation Rules | Final |
| <a id="zip-216"></a>[ZIP 216](https://zips.z.cash/zip-0216) | Require Canonical Jubjub Point Encodings | Final |
| <a id="zip-217"></a>[ZIP 217](https://zips.z.cash/zip-0217) | Aggregate Signatures | Reserved |
| <a id="zip-218"></a>[ZIP 218](https://zips.z.cash/zip-0218) | 25-second Block Target Spacing | Final |
| <a id="zip-219"></a>[ZIP 219](https://zips.z.cash/zip-0219) | Disabling Addition of New Value to the Sapling Chain Value Pool | Draft |
| <a id="zip-220"></a>[ZIP 220](https://zips.z.cash/zip-0220) | Zcash Shielded Assets | Withdrawn |
| <a id="zip-221"></a>[ZIP 221](https://zips.z.cash/zip-0221) | FlyClient - Consensus-Layer Changes | Final |
| <a id="zip-222"></a>[ZIP 222](https://zips.z.cash/zip-0222) | Transparent Zcash Extensions | Draft |
| <a id="zip-223"></a>[ZIP 223](https://zips.z.cash/zip-0223) | Reduce Block Target Spacing from 25 to 20 Seconds | Draft |
| <a id="zip-224"></a>[ZIP 224](https://zips.z.cash/zip-0224) | Orchard Shielded Protocol | Final |
| <a id="zip-225"></a>[ZIP 225](https://zips.z.cash/zip-0225) | Version 5 Transaction Format | Final |
| <a id="zip-226"></a>[ZIP 226](https://zips.z.cash/zip-0226) | Transfer and Burn of Zcash Shielded Assets | Draft |
| <a id="zip-227"></a>[ZIP 227](https://zips.z.cash/zip-0227) | Issuance of Zcash Shielded Assets | Draft |
| <a id="zip-228"></a>[ZIP 228](https://zips.z.cash/zip-0228) | Asset Swaps for Zcash Shielded Assets | Draft |
| <a id="zip-229"></a>[ZIP 229](https://zips.z.cash/zip-0229) | Version 6 Transaction Format | Final |
| <a id="zip-230"></a>[ZIP 230](https://zips.z.cash/zip-0230) | Withdrawn Version 6 Transaction Format | Withdrawn |
| <a id="zip-231"></a>[ZIP 231](https://zips.z.cash/zip-0231) | Memo Bundles | Draft |
| <a id="zip-233"></a>[ZIP 233](https://zips.z.cash/zip-0233) | Network Sustainability Mechanism: Removing Funds From Circulation | Draft |
| <a id="zip-234"></a>[ZIP 234](https://zips.z.cash/zip-0234) | Network Sustainability Mechanism: Issuance Smoothing | Draft |
| <a id="zip-235"></a>[ZIP 235](https://zips.z.cash/zip-0235) | Remove 60% of Transaction Fees From Circulation | Final |
| <a id="zip-236"></a>[ZIP 236](https://zips.z.cash/zip-0236) | Blocks should balance exactly | Final |
| <a id="zip-237"></a>[ZIP 237](https://zips.z.cash/zip-0237) | Network Sustainability Mechanism: Halving-Preserving Issuance | Final |
| <a id="zip-239"></a>[ZIP 239](https://zips.z.cash/zip-0239) | Relay of Version 5 Transactions | Final |
| <a id="zip-240"></a>[ZIP 240](https://zips.z.cash/zip-0240) | Standard Transaction Rules | Reserved |
| <a id="zip-243"></a>[ZIP 243](https://zips.z.cash/zip-0243) | Transaction Signature Validation for Sapling | Final |
| <a id="zip-244"></a>[ZIP 244](https://zips.z.cash/zip-0244) | Transaction Identifier Non-Malleability | Final |
| <a id="zip-245"></a>[ZIP 245](https://zips.z.cash/zip-0245) | Transaction Identifier Digests & Signature Validation for Transparent Zcash Extensions | Draft |
| <a id="zip-246"></a>[ZIP 246](https://zips.z.cash/zip-0246) | Digests for the Withdrawn Version 6 Transaction Format | Withdrawn |
| <a id="zip-248"></a>[ZIP 248](https://zips.z.cash/zip-0248) | Extensible Transaction Format | Draft |
| <a id="zip-250"></a>[ZIP 250](https://zips.z.cash/zip-0250) | Deployment of the Heartwood Network Upgrade | Final |
| <a id="zip-251"></a>[ZIP 251](https://zips.z.cash/zip-0251) | Deployment of the Canopy Network Upgrade | Final |
| <a id="zip-252"></a>[ZIP 252](https://zips.z.cash/zip-0252) | Deployment of the NU5 Network Upgrade | Final |
| <a id="zip-253"></a>[ZIP 253](https://zips.z.cash/zip-0253) | Deployment of the NU6 Network Upgrade | Final |
| <a id="zip-254"></a>[ZIP 254](https://zips.z.cash/zip-0254) | Deployment of the NU7 Network Upgrade (Withdrawn) | Withdrawn |
| <a id="zip-255"></a>[ZIP 255](https://zips.z.cash/zip-0255) | Deployment of the NU6.1 Network Upgrade | Final |
| <a id="zip-256"></a>[ZIP 256](https://zips.z.cash/zip-0256) | Deployment of Consensus Bug Fixes Between NU6.1 and NU6.2 | Final |
| <a id="zip-257"></a>[ZIP 257](https://zips.z.cash/zip-0257) | Deployment of the Orchard Temporary Vulnerability Mitigation and NU6.2 Network Upgrade | Final |
| <a id="zip-258"></a>[ZIP 258](https://zips.z.cash/zip-0258) | Deployment of the NU6.3 Network Upgrade | Final |
| <a id="zip-259"></a>[ZIP 259](https://zips.z.cash/zip-0259) | Deployment of the NU7 Network Upgrade | Final |
| <a id="zip-260"></a>[ZIP 260](https://zips.z.cash/zip-0260) | Extending Block Messages with Additional Authentication Data | Reserved |
| <a id="zip-270"></a>[ZIP 270](https://zips.z.cash/zip-0270) | Key Rotation for Tracked Signing Keys | Reserved |
| <a id="zip-271"></a>[ZIP 271](https://zips.z.cash/zip-0271) | Dev Fund Extension and One-Time Disbursement | Final |
| <a id="zip-273"></a>[ZIP 273](https://zips.z.cash/zip-0273) | Post-Quantum Transparent Protocol | Draft |
| <a id="zip-274"></a>[ZIP 274](https://zips.z.cash/zip-0274) | Bonsai: A Post-Quantum Transparent Signature Scheme | Draft |
| <a id="zip-280"></a>[ZIP 280](https://zips.z.cash/zip-0280) | Deployment of the NU8 Network Upgrade | Draft |
| <a id="zip-300"></a>[ZIP 300](https://zips.z.cash/zip-0300) | Cross-chain Atomic Transactions | Proposed |
| <a id="zip-301"></a>[ZIP 301](https://zips.z.cash/zip-0301) | Zcash Stratum Protocol | Active |
| <a id="zip-302"></a>[ZIP 302](https://zips.z.cash/zip-0302) | Standardized Memo Field Format | Draft |
| <a id="zip-303"></a>[ZIP 303](https://zips.z.cash/zip-0303) | Sprout Payment Disclosure | Withdrawn |
| <a id="zip-304"></a>[ZIP 304](https://zips.z.cash/zip-0304) | Sapling Address Signatures | Draft |
| <a id="zip-305"></a>[ZIP 305](https://zips.z.cash/zip-0305) | Best Practices for Hardware Wallets supporting Sapling | Reserved |
| <a id="zip-306"></a>[ZIP 306](https://zips.z.cash/zip-0306) | Security Considerations for Anchor Selection | Reserved |
| <a id="zip-307"></a>[ZIP 307](https://zips.z.cash/zip-0307) | Light Client Protocol for Payment Detection | Draft |
| <a id="zip-308"></a>[ZIP 308](https://zips.z.cash/zip-0308) | Sprout to Sapling Migration | Active |
| <a id="zip-309"></a>[ZIP 309](https://zips.z.cash/zip-0309) | Blind Off-chain Lightweight Transactions (BOLT) | Reserved |
| <a id="zip-310"></a>[ZIP 310](https://zips.z.cash/zip-0310) | Security Properties of Sapling Viewing Keys | Draft |
| <a id="zip-311"></a>[ZIP 311](https://zips.z.cash/zip-0311) | Zcash Payment Disclosures | Draft |
| <a id="zip-312"></a>[ZIP 312](https://zips.z.cash/zip-0312) | FROST for Spend Authorization Multisignatures | Draft |
| <a id="zip-313"></a>[ZIP 313](https://zips.z.cash/zip-0313) | Reduce Conventional Transaction Fee to 1000 zatoshis | Obsolete |
| <a id="zip-314"></a>[ZIP 314](https://zips.z.cash/zip-0314) | Privacy upgrades to the Zcash light client protocol | Reserved |
| <a id="zip-315"></a>[ZIP 315](https://zips.z.cash/zip-0315) | Best Practices for Wallet Implementations | Draft |
| <a id="zip-316"></a>[ZIP 316](https://zips.z.cash/zip-0316) | Unified Addresses and Unified Viewing Keys | [Revision 0] Active, [Revision 1] Withdrawn, [Revision 2] Draft |
| <a id="zip-317"></a>[ZIP 317](https://zips.z.cash/zip-0317) | Proportional Transfer Fee Mechanism | [Revision 0] Active, [Revision 1: NU6.3] Active, [Revision 2] Proposed, [Revision 3: NU8] Draft |
| <a id="zip-318"></a>[ZIP 318](https://zips.z.cash/zip-0318) | Orchard to Ironwood Migration | Draft |
| <a id="zip-319"></a>[ZIP 319](https://zips.z.cash/zip-0319) | Options for Shielded Pool Retirement | Reserved |
| <a id="zip-320"></a>[ZIP 320](https://zips.z.cash/zip-0320) | Defining an Address Type to which funds can only be sent from Transparent Addresses | Active |
| <a id="zip-321"></a>[ZIP 321](https://zips.z.cash/zip-0321) | Payment Request URIs | Active |
| <a id="zip-322"></a>[ZIP 322](https://zips.z.cash/zip-0322) | Generic Signed Message Format | Reserved |
| <a id="zip-323"></a>[ZIP 323](https://zips.z.cash/zip-0323) | Specification of getblocktemplate for Zcash | Reserved |
| <a id="zip-324"></a>[ZIP 324](https://zips.z.cash/zip-0324) | URI-Encapsulated Payments | Draft |
| <a id="zip-325"></a>[ZIP 325](https://zips.z.cash/zip-0325) | Account Metadata Keys | Draft |
| <a id="zip-326"></a>[ZIP 326](https://zips.z.cash/zip-0326) | NU6.3 Consequences for Wallets | Draft |
| <a id="zip-332"></a>[ZIP 332](https://zips.z.cash/zip-0332) | Wallet Recovery from zcashd HD Seeds | Reserved |
| <a id="zip-333"></a>[ZIP 333](https://zips.z.cash/zip-0333) | Post-Quantum Transparent Key and Address Derivation | Draft |
| <a id="zip-339"></a>[ZIP 339](https://zips.z.cash/zip-0339) | Wallet Recovery Words | Reserved |
| <a id="zip-350"></a>[ZIP 350](https://zips.z.cash/zip-0350) | Bech32m | Reserved |
| <a id="zip-374"></a>[ZIP 374](https://zips.z.cash/zip-0374) | Partially Created Zcash Transaction Format | [Revision 0] Draft |
| <a id="zip-400"></a>[ZIP 400](https://zips.z.cash/zip-0400) | Wallet.dat format | Draft |
| <a id="zip-401"></a>[ZIP 401](https://zips.z.cash/zip-0401) | Addressing Mempool Denial-of-Service | Active |
| <a id="zip-402"></a>[ZIP 402](https://zips.z.cash/zip-0402) | New Wallet Database Format | Reserved |
| <a id="zip-403"></a>[ZIP 403](https://zips.z.cash/zip-0403) | Verification Behaviour of zcashd | Reserved |
| <a id="zip-416"></a>[ZIP 416](https://zips.z.cash/zip-0416) | Spending Key Derivation in the `zcashd` wallet | Reserved |
| <a id="zip-1001"></a>[ZIP 1001](https://zips.z.cash/zip-1001) | Keep the Block Distribution as Initially Defined — 90% to Miners | Obsolete |
| <a id="zip-1002"></a>[ZIP 1002](https://zips.z.cash/zip-1002) | Opt-in Donation Feature | Obsolete |
| <a id="zip-1003"></a>[ZIP 1003](https://zips.z.cash/zip-1003) | 20% Split Evenly Between the ECC and the Zcash Foundation, and a Voting System Mandate | Obsolete |
| <a id="zip-1004"></a>[ZIP 1004](https://zips.z.cash/zip-1004) | Miner-Directed Dev Fund | Obsolete |
| <a id="zip-1005"></a>[ZIP 1005](https://zips.z.cash/zip-1005) | Zcash Community Funding System | Obsolete |
| <a id="zip-1006"></a>[ZIP 1006](https://zips.z.cash/zip-1006) | Development Fund of 10% to a 2-of-3 Multisig with Community-Involved Third Entity | Obsolete |
| <a id="zip-1007"></a>[ZIP 1007](https://zips.z.cash/zip-1007) | Enforce Development Fund Commitments with a Legal Charter | Obsolete |
| <a id="zip-1008"></a>[ZIP 1008](https://zips.z.cash/zip-1008) | Fund ECC for Two More Years | Obsolete |
| <a id="zip-1009"></a>[ZIP 1009](https://zips.z.cash/zip-1009) | Five-Entity Strategic Council | Obsolete |
| <a id="zip-1010"></a>[ZIP 1010](https://zips.z.cash/zip-1010) | Compromise Dev Fund Proposal With Diverse Funding Streams | Obsolete |
| <a id="zip-1011"></a>[ZIP 1011](https://zips.z.cash/zip-1011) | Decentralize the Dev Fee | Obsolete |
| <a id="zip-1012"></a>[ZIP 1012](https://zips.z.cash/zip-1012) | Dev Fund to ECC + ZF + Major Grants | Obsolete |
| <a id="zip-1013"></a>[ZIP 1013](https://zips.z.cash/zip-1013) | Keep It Simple, Zcashers: 10% to ECC, 10% to ZF | Obsolete |
| <a id="zip-1014"></a>[ZIP 1014](https://zips.z.cash/zip-1014) | Establishing a Dev Fund for ECC, ZF, and Major Grants | Active |
| <a id="zip-1015"></a>[ZIP 1015](https://zips.z.cash/zip-1015) | Block Subsidy Allocation for Non-Direct Development Funding | Active |
| <a id="zip-1016"></a>[ZIP 1016](https://zips.z.cash/zip-1016) | Community and Coinholder Funding Model | Active |
| <a id="zip-1017"></a>[ZIP 1017](https://zips.z.cash/zip-1017) | Winding Down Zcash Community Grants and Removal of ZCG Funds to the Network Sustainability Mechanism | Draft |
| <a id="zip-1018"></a>[ZIP 1018](https://zips.z.cash/zip-1018) | Future Dev and Legal Defense Fund Lockbox, and Removal of 50,000 ZEC of ZCG Funds to the Network Sustainability Mechanism | Draft |
| <a id="zip-1019"></a>[ZIP 1019](https://zips.z.cash/zip-1019) | Zcash Adoption Pool (ZAP) | Draft |
| <a id="zip-2001"></a>[ZIP 2001](https://zips.z.cash/zip-2001) | Lockbox Funding Streams | Final |
| <a id="zip-2002"></a>[ZIP 2002](https://zips.z.cash/zip-2002) | Explicit Fees | Draft |
| <a id="zip-2003"></a>[ZIP 2003](https://zips.z.cash/zip-2003) | Disallow version 4 transactions | Final |
| <a id="zip-2004"></a>[ZIP 2004](https://zips.z.cash/zip-2004) | Remove the dependency of consensus on note encryption | Draft |
| <a id="zip-2005"></a>[ZIP 2005](https://zips.z.cash/zip-2005) | Ironwood Quantum Recoverability | Final |
| <a id="zip-2006"></a>[ZIP 2006](https://zips.z.cash/zip-2006) | Restricting Transfers into the Orchard Pool | Final |
| <a id="zip-2007"></a>[ZIP 2007](https://zips.z.cash/zip-2007) | Quantum Recoverability for a Subset of Transparent Addresses | Reserved |
| <a id="zip-2008"></a>[ZIP 2008](https://zips.z.cash/zip-2008) | Update to `FS_FPF_ZCG_H3` address list | Final |
| <a id="zip-2009"></a>[ZIP 2009](https://zips.z.cash/zip-2009) | Reduce Marginal Fee to 1000 Zatoshis and Raise the Weight Ratio Cap to 10 | Proposed |
