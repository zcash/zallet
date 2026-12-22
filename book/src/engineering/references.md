# References

This page pins the sources that the engineering guide cites and says how to
obtain them. [Protocol references](protocol-references.md) maps each protocol
topic to its source. [Conventions](conventions.md#citations) gives the citation
formats.

## Revisions

| Source | Revision |
|---|---|
| Zallet | [`60175376b95cbab0cb833b6d3258b236aba390c8`](https://github.com/zcash/zallet/tree/60175376b95cbab0cb833b6d3258b236aba390c8) (`main`, four commits after release `v0.1.0-beta.5`) |
| <a id="zcashd"></a>`zcashd` | [`558f686599586f55def3db86955d74d3be44605e`](https://github.com/zcash/zcash/tree/558f686599586f55def3db86955d74d3be44605e) |
| ZIPs and <a id="protocol-specification"></a>[protocol specification](https://zips.z.cash/protocol/protocol.pdf) | [`zcash/zips`](https://github.com/zcash/zips) at `6778cba`, read on 2026-12-17 |
| <a id="integration-tests"></a>Integration tests | [`zcash/integration-tests`](https://github.com/zcash/integration-tests) at `91b3dca71` |
| <a id="librustzcash"></a>[librustzcash](https://github.com/zcash/librustzcash) and <a id="zebra"></a>[Zebra](https://github.com/ZcashFoundation/zebra) | The released crates listed in [Crates](#crates) |

The published ZIPs and protocol specification follow the head of their
repository and can be later than the pinned revision.

To obtain the sources and check the guide against them, from the root of a
Zallet checkout:

```sh
git clone https://github.com/zcash/zcash ../zcash
git -C ../zcash checkout 558f686599586f55def3db86955d74d3be44605e
git clone https://github.com/zcash/zips ../zips
git -C ../zips checkout 6778cba
cargo fetch --locked
cargo fetch --locked --manifest-path backends/zebra/Cargo.toml
book/engineering-tools/check.py --zcashd-src ../zcash --zips-src ../zips
```

## Crates

Each link opens the pinned version. [Dependencies](architecture/dependencies.md#zcash-ecosystem-crates)
gives the version of these crates in each lockfile and their use in Zallet:

- <a id="abscissa_core"></a>[`abscissa_core`](https://docs.rs/crate/abscissa_core/0.9.0)
- <a id="abscissa_tokio"></a>[`abscissa_tokio`](https://docs.rs/crate/abscissa_tokio/0.9.0)
- <a id="age-crate"></a>[`age`](https://docs.rs/crate/age/0.12.1)
- <a id="hyper"></a>[`hyper`](https://docs.rs/crate/hyper/1.10.1)
- <a id="incrementalmerkletree"></a>[`incrementalmerkletree`](https://docs.rs/crate/incrementalmerkletree/0.9.2)
- <a id="jsonrpsee"></a>[`jsonrpsee`](https://docs.rs/crate/jsonrpsee/0.24.11)
- <a id="libsqlite3-sys"></a>[`libsqlite3-sys`](https://docs.rs/crate/libsqlite3-sys/0.35.0)
- <a id="orchard"></a>[`orchard`](https://docs.rs/crate/orchard/0.17.0)
- <a id="pczt"></a>[`pczt`](https://docs.rs/crate/pczt/0.11.0)
- <a id="rusqlite"></a>[`rusqlite`](https://docs.rs/crate/rusqlite/0.37.0)
- <a id="sapling-crypto"></a>[`sapling-crypto`](https://docs.rs/crate/sapling-crypto/0.10.0)
- <a id="schemerz"></a>[`schemerz`](https://docs.rs/crate/schemerz/0.3.0)
- <a id="shardtree"></a>[`shardtree`](https://docs.rs/crate/shardtree/0.8.2)
- <a id="tokio"></a>[`tokio`](https://docs.rs/crate/tokio/1.52.3)
- <a id="tower"></a>[`tower`](https://docs.rs/crate/tower/0.4.13)
- <a id="tracing-subscriber"></a>[`tracing-subscriber`](https://docs.rs/crate/tracing-subscriber/0.3.23)
- <a id="trycmd"></a>[`trycmd`](https://docs.rs/crate/trycmd/1.2.1)
- <a id="zcash_address"></a>[`zcash_address`](https://docs.rs/crate/zcash_address/0.15.1)
- <a id="zcash_client_backend"></a>[`zcash_client_backend`](https://docs.rs/crate/zcash_client_backend/0.26.0)
- <a id="zcash_client_sqlite"></a>[`zcash_client_sqlite`](https://docs.rs/crate/zcash_client_sqlite/0.24.0)
- <a id="zcash_encoding"></a>[`zcash_encoding`](https://docs.rs/crate/zcash_encoding/0.6.0)
- <a id="zcash_keys"></a>[`zcash_keys`](https://docs.rs/crate/zcash_keys/0.18.1)
- <a id="zcash_note_encryption"></a>[`zcash_note_encryption`](https://docs.rs/crate/zcash_note_encryption/0.5.1)
- <a id="zcash_primitives"></a>[`zcash_primitives`](https://docs.rs/crate/zcash_primitives/0.32.1)
- <a id="zcash_proofs"></a>[`zcash_proofs`](https://docs.rs/crate/zcash_proofs/0.32.0)
- <a id="zcash_protocol"></a>[`zcash_protocol`](https://docs.rs/crate/zcash_protocol/0.12.1)
- <a id="zcash_script"></a>[`zcash_script`](https://docs.rs/crate/zcash_script/0.7.1)
- <a id="zcash_transparent"></a>[`zcash_transparent`](https://docs.rs/crate/zcash_transparent/0.13.1)
- <a id="zebra-chain"></a>[`zebra-chain`](https://docs.rs/crate/zebra-chain/20.0.0)
- <a id="zebra-rpc"></a>[`zebra-rpc`](https://docs.rs/crate/zebra-rpc/25.0.0)
- <a id="zebra-state"></a>[`zebra-state`](https://docs.rs/crate/zebra-state/22.0.0)
- <a id="zewif"></a>[`zewif`](https://docs.rs/crate/zewif/1.0.0-rc.3)
- <a id="zewif-zcashd"></a>[`zewif-zcashd`](https://docs.rs/crate/zewif-zcashd/0.1.0-rc.9)
- <a id="zip32"></a>[`zip32`](https://docs.rs/crate/zip32/0.3.0)
- <a id="zip321"></a>[`zip321`](https://docs.rs/crate/zip321/0.11.0)

Crates that are only cited, with the version in the lockfiles at the Zallet
revision:

| Crate | Version |
|---|---|
| <a id="clap_builder"></a>[`clap_builder`](https://docs.rs/crate/clap_builder/4.6.0) | 4.6.0 |
| <a id="console-subscriber"></a>[`console-subscriber`](https://docs.rs/crate/console-subscriber/0.5.0) | 0.5.0 |
| <a id="jsonrpsee-core"></a>[`jsonrpsee-core`](https://docs.rs/crate/jsonrpsee-core/0.24.11) | 0.24.11 |
| <a id="jsonrpsee-http-client"></a>[`jsonrpsee-http-client`](https://docs.rs/crate/jsonrpsee-http-client/0.24.11) | 0.24.11 |
| <a id="jsonrpsee-proc-macros"></a>[`jsonrpsee-proc-macros`](https://docs.rs/crate/jsonrpsee-proc-macros/0.24.11) | 0.24.11 |
| <a id="jsonrpsee-server"></a>[`jsonrpsee-server`](https://docs.rs/crate/jsonrpsee-server/0.24.11) | 0.24.11 |
| <a id="jsonrpsee-types"></a>[`jsonrpsee-types`](https://docs.rs/crate/jsonrpsee-types/0.24.11) | 0.24.11 |
| <a id="rust-embed"></a>[`rust-embed`](https://docs.rs/crate/rust-embed/8.11.0) | 8.11.0 |
| <a id="tempfile"></a>[`tempfile`](https://docs.rs/crate/tempfile/3.27.0) | 3.27.0 |
| <a id="zebra-consensus"></a>[`zebra-consensus`](https://docs.rs/crate/zebra-consensus/24.0.0) | 24.0.0 |
| <a id="zebra-network"></a>[`zebra-network`](https://docs.rs/crate/zebra-network/21.0.0) | 21.0.0 (Zebra backend lockfile only) |

## Zcash Improvement Proposals

The proposals that the guide cites, with the title and status in the header of
each at the pinned revision.

| ZIP | Title | Status |
|---|---|---|
| <a id="zip-0"></a>[ZIP 0](https://zips.z.cash/zip-0000) | ZIP Process | Active |
| <a id="zip-32"></a>[ZIP 32](https://zips.z.cash/zip-0032) | Shielded Hierarchical Deterministic Wallets | Final |
| <a id="zip-48"></a>[ZIP 48](https://zips.z.cash/zip-0048) | Transparent Multisig Wallets | Draft |
| <a id="zip-200"></a>[ZIP 200](https://zips.z.cash/zip-0200) | Network Upgrade Mechanism | Final |
| <a id="zip-201"></a>[ZIP 201](https://zips.z.cash/zip-0201) | Network Peer Management for Overwinter | Final |
| <a id="zip-203"></a>[ZIP 203](https://zips.z.cash/zip-0203) | Transaction Expiry | Final |
| <a id="zip-205"></a>[ZIP 205](https://zips.z.cash/zip-0205) | Deployment of the Sapling Network Upgrade | Final |
| <a id="zip-206"></a>[ZIP 206](https://zips.z.cash/zip-0206) | Deployment of the Blossom Network Upgrade | Final |
| <a id="zip-209"></a>[ZIP 209](https://zips.z.cash/zip-0209) | Prohibit Out-of-Range Chain Value Pool Balances | Final |
| <a id="zip-211"></a>[ZIP 211](https://zips.z.cash/zip-0211) | Disabling Addition of New Value to the Sprout Chain Value Pool | Final |
| <a id="zip-212"></a>[ZIP 212](https://zips.z.cash/zip-0212) | Allow Recipient to Derive Ephemeral Secret from Note Plaintext | Final |
| <a id="zip-213"></a>[ZIP 213](https://zips.z.cash/zip-0213) | Shielded Coinbase | Final |
| <a id="zip-218"></a>[ZIP 218](https://zips.z.cash/zip-0218) | 25-second Block Target Spacing | Final |
| <a id="zip-219"></a>[ZIP 219](https://zips.z.cash/zip-0219) | Disabling Addition of New Value to the Sapling Chain Value Pool | Draft |
| <a id="zip-225"></a>[ZIP 225](https://zips.z.cash/zip-0225) | Version 5 Transaction Format | Final |
| <a id="zip-229"></a>[ZIP 229](https://zips.z.cash/zip-0229) | Version 6 Transaction Format | Final |
| <a id="zip-231"></a>[ZIP 231](https://zips.z.cash/zip-0231) | Memo Bundles | Draft |
| <a id="zip-233"></a>[ZIP 233](https://zips.z.cash/zip-0233) | Network Sustainability Mechanism: Removing Funds From Circulation | Draft |
| <a id="zip-244"></a>[ZIP 244](https://zips.z.cash/zip-0244) | Transaction Identifier Non-Malleability | Final |
| <a id="zip-248"></a>[ZIP 248](https://zips.z.cash/zip-0248) | Extensible Transaction Format | Draft |
| <a id="zip-250"></a>[ZIP 250](https://zips.z.cash/zip-0250) | Deployment of the Heartwood Network Upgrade | Final |
| <a id="zip-251"></a>[ZIP 251](https://zips.z.cash/zip-0251) | Deployment of the Canopy Network Upgrade | Final |
| <a id="zip-252"></a>[ZIP 252](https://zips.z.cash/zip-0252) | Deployment of the NU5 Network Upgrade | Final |
| <a id="zip-253"></a>[ZIP 253](https://zips.z.cash/zip-0253) | Deployment of the NU6 Network Upgrade | Final |
| <a id="zip-255"></a>[ZIP 255](https://zips.z.cash/zip-0255) | Deployment of the NU6.1 Network Upgrade | Final |
| <a id="zip-257"></a>[ZIP 257](https://zips.z.cash/zip-0257) | Deployment of the Orchard Temporary Vulnerability Mitigation and NU6.2 Network Upgrade | Final |
| <a id="zip-258"></a>[ZIP 258](https://zips.z.cash/zip-0258) | Deployment of the NU6.3 Network Upgrade | Final |
| <a id="zip-259"></a>[ZIP 259](https://zips.z.cash/zip-0259) | Deployment of the NU7 Network Upgrade | Final |
| <a id="zip-273"></a>[ZIP 273](https://zips.z.cash/zip-0273) | Post-Quantum Transparent Protocol | Draft |
| <a id="zip-280"></a>[ZIP 280](https://zips.z.cash/zip-0280) | Deployment of the NU8 Network Upgrade | Draft |
| <a id="zip-302"></a>[ZIP 302](https://zips.z.cash/zip-0302) | Standardized Memo Field Format | Draft |
| <a id="zip-308"></a>[ZIP 308](https://zips.z.cash/zip-0308) | Sprout to Sapling Migration | Active |
| <a id="zip-315"></a>[ZIP 315](https://zips.z.cash/zip-0315) | Best Practices for Wallet Implementations | Draft |
| <a id="zip-316"></a>[ZIP 316](https://zips.z.cash/zip-0316) | Unified Addresses and Unified Viewing Keys | [Revision 0] Active, [Revision 1] Withdrawn, [Revision 2] Draft |
| <a id="zip-317"></a>[ZIP 317](https://zips.z.cash/zip-0317) | Proportional Transfer Fee Mechanism | [Revision 0] Active, [Revision 1: NU6.3] Active, [Revision 2] Proposed, [Revision 3: NU8] Draft |
| <a id="zip-318"></a>[ZIP 318](https://zips.z.cash/zip-0318) | Orchard to Ironwood Migration | Draft |
| <a id="zip-320"></a>[ZIP 320](https://zips.z.cash/zip-0320) | Defining an Address Type to which funds can only be sent from Transparent Addresses | Active |
| <a id="zip-321"></a>[ZIP 321](https://zips.z.cash/zip-0321) | Payment Request URIs | Active |
| <a id="zip-322"></a>[ZIP 322](https://zips.z.cash/zip-0322) | Generic Signed Message Format | Reserved |
| <a id="zip-326"></a>[ZIP 326](https://zips.z.cash/zip-0326) | NU6.3 Consequences for Wallets | Draft |
| <a id="zip-333"></a>[ZIP 333](https://zips.z.cash/zip-0333) | Post-Quantum Transparent Key and Address Derivation | Draft |
| <a id="zip-374"></a>[ZIP 374](https://zips.z.cash/zip-0374) | Partially Created Zcash Transaction Format | [Revision 0] Draft |
| <a id="zip-400"></a>[ZIP 400](https://zips.z.cash/zip-0400) | Wallet.dat format | Draft |
| <a id="zip-1018"></a>[ZIP 1018](https://zips.z.cash/zip-1018) | Future Dev and Legal Defense Fund Lockbox, and Removal of 50,000 ZEC of ZCG Funds to the Network Sustainability Mechanism | Draft |
| <a id="zip-2001"></a>[ZIP 2001](https://zips.z.cash/zip-2001) | Lockbox Funding Streams | Final |
| <a id="zip-2003"></a>[ZIP 2003](https://zips.z.cash/zip-2003) | Disallow version 4 transactions | Final |
| <a id="zip-2005"></a>[ZIP 2005](https://zips.z.cash/zip-2005) | Ironwood Quantum Recoverability | Final |
| <a id="zip-2006"></a>[ZIP 2006](https://zips.z.cash/zip-2006) | Restricting Transfers into the Orchard Pool | Final |
| <a id="zip-2009"></a>[ZIP 2009](https://zips.z.cash/zip-2009) | Reduce Marginal Fee to 1000 Zatoshis and Raise the Weight Ratio Cap to 10 | Proposed |

## Standards and methods

| Source | Location |
|---|---|
| <a id="bcp-14"></a>BCP 14 | [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119), [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174) |
| <a id="bip-39"></a>BIP 39 | [bip-0039](https://github.com/bitcoin/bips/blob/master/bip-0039.mediawiki) |
| <a id="age"></a>age | [age-encryption.org/v1](https://age-encryption.org/v1) |
| <a id="json-rpc"></a>JSON-RPC 2.0 | [jsonrpc.org](https://www.jsonrpc.org/specification) |
| <a id="uml"></a>UML 2.5.1 | [formal/2017-12-05](https://www.omg.org/spec/UML/2.5.1) |
| <a id="c4"></a>C4 model | [c4model.com](https://c4model.com/) |
| <a id="arc42"></a>arc42 | [arc42.org](https://arc42.org/overview) |
| <a id="architecture-decision-records"></a>Architecture decision records | [Nygard 2011](https://cognitect.com/blog/2011/11/15/documenting-architecture-decisions) |
| <a id="plantuml"></a>PlantUML 1.2026.7, with its bundled C4 library | [plantuml.com](https://plantuml.com/) |
