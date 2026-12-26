# Changelog

## [0.16.0](https://github.com/metaneutrons/knx-rs/compare/v0.15.0...v0.16.0) (2026-12-26)


### Features

* **device:** support opt-in System B dual application programs ([#145](https://github.com/metaneutrons/knx-rs/issues/145)) ([9bcefa8](https://github.com/metaneutrons/knx-rs/commit/9bcefa84a87c31bf5342dc67a7af9f28f8ee0c3d))


### Bug Fixes

* support System B commissioning and opt-in loopback management ([#143](https://github.com/metaneutrons/knx-rs/issues/143)) ([987f61b](https://github.com/metaneutrons/knx-rs/commit/987f61b044ac09e877fe6f2d79e9cbff37c5022c))

## [0.15.0](https://github.com/metaneutrons/knx-rs/compare/v0.14.1...v0.15.0) (2026-12-20)


### Features

* migrate product signing to RSA 0.10 and raise MSRV to Rust 1.96 ([#141](https://github.com/metaneutrons/knx-rs/issues/141)) ([bc1a941](https://github.com/metaneutrons/knx-rs/commit/bc1a941be40d5dc08acf29c001e852f048cc9879))

## [0.14.1](https://github.com/metaneutrons/knx-rs/compare/v0.14.0...v0.14.1) (2026-12-20)


### Bug Fixes

* **contrib:** enforce the CLA for contributors on every pull request ([#128](https://github.com/metaneutrons/knx-rs/issues/128)) ([51c6c91](https://github.com/metaneutrons/knx-rs/commit/51c6c9127ebd4587b1e341d2474217a326a68d76))
* **deps:** resolve lockfile security advisories and yanked dependencies ([#134](https://github.com/metaneutrons/knx-rs/issues/134)) ([aea9006](https://github.com/metaneutrons/knx-rs/commit/aea9006d6d5190c72a7de262aa623e80b3ee38bb))

## [0.14.0](https://github.com/metaneutrons/knx-rs/compare/v0.13.0...v0.14.0) (2026-11-01)


### ⚠ BREAKING CHANGES

* **core:** support every DPT main group of the KNX standard ([#118](https://github.com/metaneutrons/knx-rs/issues/118))

### Features

* **contrib:** add contribution licence and declaration check ([#116](https://github.com/metaneutrons/knx-rs/issues/116)) ([a146fc2](https://github.com/metaneutrons/knx-rs/commit/a146fc25256b0c3cfcd591ed368337bac4fc96cb))
* **core:** add typed access to settled multi-field DPTs ([#119](https://github.com/metaneutrons/knx-rs/issues/119)) ([0ecb9ae](https://github.com/metaneutrons/knx-rs/commit/0ecb9ae4a283cc851715a1fea97ef0815ac4d93b))
* **core:** support every DPT main group of the KNX standard ([#118](https://github.com/metaneutrons/knx-rs/issues/118)) ([b9bf927](https://github.com/metaneutrons/knx-rs/commit/b9bf92793e1141dcf9cd8a52b4cdb66a3652b36f))

## [0.13.0](https://github.com/metaneutrons/knx-rs/compare/v0.12.0...v0.13.0) (2026-10-30)


### Features

* **ip:** answer search and description requests when given a device description ([#114](https://github.com/metaneutrons/knx-rs/issues/114)) ([11c5251](https://github.com/metaneutrons/knx-rs/commit/11c52513f88a7bb19f2dc70db5b567cb296a543a))
* **ip:** answer SEARCH_REQUEST_EXTENDED and honour its search parameters ([#115](https://github.com/metaneutrons/knx-rs/issues/115)) ([c0c0947](https://github.com/metaneutrons/knx-rs/commit/c0c09477d24c3f311fd1040968dcea5c40341340))


### Bug Fixes

* **ip:** send to each tunnel client from its own queue and delay a retry after a failed send ([#112](https://github.com/metaneutrons/knx-rs/issues/112)) ([dc55242](https://github.com/metaneutrons/knx-rs/commit/dc55242a47c6d86d1195d8e5e8c88b0b1408bb84))

## [0.12.0](https://github.com/metaneutrons/knx-rs/compare/v0.11.0...v0.12.0) (2026-10-29)


### Features

* **ip:** confirm the L_Data.req of a tunnel client with an L_Data.con ([06df1ee](https://github.com/metaneutrons/knx-rs/commit/06df1ee8cd8f3e96688d8e84f3afe2cc70187bc0))
* **ip:** make DeviceServer stoppable and release its socket on stop and drop ([1a6113a](https://github.com/metaneutrons/knx-rs/commit/1a6113adcaf8d48d5b586000f7c10900144995cc))


### Bug Fixes

* **device:** answer a memory read longer than 15 octets instead of asserting ([f5aedac](https://github.com/metaneutrons/knx-rs/commit/f5aedac8dee430744966ed32b26123a4b5746cb0))
* **device:** answer a request that came over a connection on that connection ([f5aedac](https://github.com/metaneutrons/knx-rs/commit/f5aedac8dee430744966ed32b26123a4b5746cb0))
* **device:** keep the count and address of connected A_Memory services ([f5aedac](https://github.com/metaneutrons/knx-rs/commit/f5aedac8dee430744966ed32b26123a4b5746cb0))
* **device:** read A_Restart master reset fields as the APDU decoder delivers them ([f5aedac](https://github.com/metaneutrons/knx-rs/commit/f5aedac8dee430744966ed32b26123a4b5746cb0))
* **ip:** acknowledge tunnelling requests while waiting for an ack ([1a6113a](https://github.com/metaneutrons/knx-rs/commit/1a6113adcaf8d48d5b586000f7c10900144995cc))
* **ip:** deliver frames from DeviceServer as L_Data.ind ([1a6113a](https://github.com/metaneutrons/knx-rs/commit/1a6113adcaf8d48d5b586000f7c10900144995cc))
* **ip:** drop a tunnel client that does not acknowledge a frame ([1a6113a](https://github.com/metaneutrons/knx-rs/commit/1a6113adcaf8d48d5b586000f7c10900144995cc))
* **ip:** never let the device server task wait for its consumer ([1a6113a](https://github.com/metaneutrons/knx-rs/commit/1a6113adcaf8d48d5b586000f7c10900144995cc))

## [0.11.0](https://github.com/metaneutrons/knx-rs/compare/v0.10.1...v0.11.0) (2026-10-24)


### ⚠ BREAKING CHANGES

* remove the items deprecated since 0.3.1 ([#96](https://github.com/metaneutrons/knx-rs/issues/96))
* **prod:** keep zip, quick-xml and rsa types out of the public API ([#95](https://github.com/metaneutrons/knx-rs/issues/95))
* **prod:** move to zip 9 for RUSTSEC-2026-0367 to 0369; KnxprodError::Zip now wraps zip 9's ZipError

### Bug Fixes

* **deps:** update rustls, rustls-webpki, webpki-roots and tokio for RUSTSEC-2026-0346 to 0349, 0381, 0382 and 0386 ([c4be7ae](https://github.com/metaneutrons/knx-rs/commit/c4be7aefca57acdcd95bf940e7a30b38f799ef02))
* **prod:** move to zip 9 for RUSTSEC-2026-0367 to 0369; KnxprodError::Zip now wraps zip 9's ZipError ([c4be7ae](https://github.com/metaneutrons/knx-rs/commit/c4be7aefca57acdcd95bf940e7a30b38f799ef02))


### Code Refactoring

* **prod:** keep zip, quick-xml and rsa types out of the public API ([#95](https://github.com/metaneutrons/knx-rs/issues/95)) ([b1a1ad8](https://github.com/metaneutrons/knx-rs/commit/b1a1ad896a190adf0dcdcdd99a9a6b7050cae7f1))
* remove the items deprecated since 0.3.1 ([#96](https://github.com/metaneutrons/knx-rs/issues/96)) ([489de5e](https://github.com/metaneutrons/knx-rs/commit/489de5e4a77d9a3318c8e4d67b0bfc3fa1f53744))

## [0.10.1](https://github.com/metaneutrons/knx-rs/compare/v0.10.0...v0.10.1) (2026-09-27)


### Bug Fixes

* expose router-reported routing losses ([c2b7525](https://github.com/metaneutrons/knx-rs/commit/c2b7525f37e13904b7e54b81ca9c818226ba2287))

## [0.10.0](https://github.com/metaneutrons/knx-rs/compare/v0.9.2...v0.10.0) (2026-09-21)


### ⚠ BREAKING CHANGES

* **ip:** remove inferred group-value methods ([#72](https://github.com/metaneutrons/knx-rs/issues/72))

### Bug Fixes

* **deps:** update rustls to 0.23.45 ([#80](https://github.com/metaneutrons/knx-rs/issues/80)) ([1d379f9](https://github.com/metaneutrons/knx-rs/commit/1d379f99f982b29baf322e86656aa5a66086ccad))
* **device:** encode group values from DPT wire size ([#75](https://github.com/metaneutrons/knx-rs/issues/75)) ([7f7a6f7](https://github.com/metaneutrons/knx-rs/commit/7f7a6f70e14c87b56a071dc3ee0163b69914c74e))


### Code Refactoring

* **ip:** remove inferred group-value methods ([#72](https://github.com/metaneutrons/knx-rs/issues/72)) ([eeb931b](https://github.com/metaneutrons/knx-rs/commit/eeb931b3e05c6159ed634541ece3356a3f7f3eb1))

## [0.9.2](https://github.com/metaneutrons/knx-rs/compare/v0.9.1...v0.9.2) (2026-09-11)


### Bug Fixes

* **ip:** derive group-value encoding from DPT wire size ([#69](https://github.com/metaneutrons/knx-rs/issues/69)) ([f1b5079](https://github.com/metaneutrons/knx-rs/commit/f1b50794abedcd3dde2bdd1d748d9e4d48ccae81))

## [0.9.1](https://github.com/metaneutrons/knx-rs/compare/v0.9.0...v0.9.1) (2026-09-05)


### Bug Fixes

* **prod:** encode ETS identity components and memory types ([#62](https://github.com/metaneutrons/knx-rs/issues/62)) ([36513c2](https://github.com/metaneutrons/knx-rs/commit/36513c24bdc4e799b4c4ec012150cada0800e687))

## [0.9.0](https://github.com/metaneutrons/knx-rs/compare/v0.8.0...v0.9.0) (2026-09-02)


### ⚠ BREAKING CHANGES

* **core:** rename KnxIpError, add KNXnet/IP constants and builders

### Features

* **device:** serve PID_IO_LIST so ETS can enumerate interface objects ([d172931](https://github.com/metaneutrons/knx-rs/commit/d172931e733d6dafaaf174c694d88ccc3022f147))
* **device:** System-B conformance (unsecured) — decode fix + Tier-1/Tier-2 ([1e66ebe](https://github.com/metaneutrons/knx-rs/commit/1e66ebec35e53c6baff2b463f41c1f7898bb5ee9))
* **examples:** demo client and ETS-programmable device ([85f59d5](https://github.com/metaneutrons/knx-rs/commit/85f59d50dec269ea8913fc11dd1025001c8deef7))
* **ip:** object-safe KnxConnection, IPv6 support, source validation ([c57fa3c](https://github.com/metaneutrons/knx-rs/commit/c57fa3cd344ad65910efd0f81241515da04b369a))
* **ip:** structured error variants and a Result alias ([4cded38](https://github.com/metaneutrons/knx-rs/commit/4cded3830eb8403e7f9af7f03bd5652db5282fec))
* **knx-core:** KNX protocol types, addresses, CEMI frames, and DPT conversions ([6a92231](https://github.com/metaneutrons/knx-rs/commit/6a92231e82c8cfc370477844f7a9f27e914b43e4))
* **knx-device:** KNX device stack with ETS programming support ([1241833](https://github.com/metaneutrons/knx-rs/commit/1241833835c64ca1ee7c5cc5c070ed51dce64251))
* **knx-ip:** async KNXnet/IP tunnel, router, discovery, and device server ([3f21b7f](https://github.com/metaneutrons/knx-rs/commit/3f21b7f54f8cd613456f8cb0be4fd43ad6b17ccc))
* **knx-prod:** cross-platform .knxprod generator with ETS hash verification ([aaa4fce](https://github.com/metaneutrons/knx-rs/commit/aaa4fced2903f4a3b6c6bd63e4c1dfef16e0a600))
* **knx-tp:** TP-UART data link layer for embedded targets ([de8cc73](https://github.com/metaneutrons/knx-rs/commit/de8cc7390090c783bba6fb4d73eaef170a496eb1))
* **prod:** author by-name/suffix lookups for data-driven builders ([#41](https://github.com/metaneutrons/knx-rs/issues/41)) ([9810889](https://github.com/metaneutrons/knx-rs/commit/98108893a34223163357ba2bda390039c02fce8a))
* **prod:** code-first ETS product XML authoring (author module + knxprod! DSL) ([#32](https://github.com/metaneutrons/knx-rs/issues/32)) ([5b7ffd0](https://github.com/metaneutrons/knx-rs/commit/5b7ffd02cca595eb610dcf5b43543503383fe219))
* **prod:** renumber ids to integers + validate for ETS import ([#29](https://github.com/metaneutrons/knx-rs/issues/29)) ([f4b0d1d](https://github.com/metaneutrons/knx-rs/commit/f4b0d1d42c9fb609d552ea5a003855d24a54d327))
* **prod:** user-supplied-key .knxprod RSA signing ([#17](https://github.com/metaneutrons/knx-rs/issues/17)) ([5a1d84b](https://github.com/metaneutrons/knx-rs/commit/5a1d84b6721ddbffb4d2ed65a83f0ca3fe93824d))
* **toolchain:** raise MSRV to Rust 1.94 ([#50](https://github.com/metaneutrons/knx-rs/issues/50)) ([3713089](https://github.com/metaneutrons/knx-rs/commit/3713089ad19393bca0e099bacd55c581469184af))


### Bug Fixes

* add version to inter-crate path dependencies for crates.io ([893405e](https://github.com/metaneutrons/knx-rs/commit/893405e11f78f789829e94290e5a5a2dd1e1fdcf))
* **apdu:** keep basic-memory/ADC count byte during APDU decode ([75625b5](https://github.com/metaneutrons/knx-rs/commit/75625b5ee9c035c571b2311fdb4d2bf9aa58f37d))
* **api:** restore 0.2 back-compat via deprecated shims ([2eb8cfc](https://github.com/metaneutrons/knx-rs/commit/2eb8cfc155d1f7c14b453a465c65e00cdc6930a9))
* **ci:** add retry logic and longer wait for crates.io index propagation ([dac60fa](https://github.com/metaneutrons/knx-rs/commit/dac60faa9135d984057057da2ef09563597f1bda))
* **ci:** correct publish order to respect dependency graph ([c7bc168](https://github.com/metaneutrons/knx-rs/commit/c7bc168ad5a8e24a95498477b42367e6fd51dd5a))
* **ci:** drop invalid cargo versioning-strategy from Dependabot config ([#34](https://github.com/metaneutrons/knx-rs/issues/34)) ([761f621](https://github.com/metaneutrons/knx-rs/commit/761f62135841842a2a0f7d12b123f737808908dd))
* **ci:** fix clippy manual-assert-eq warning and verify all targets in release-please ([#27](https://github.com/metaneutrons/knx-rs/issues/27)) ([0616e0d](https://github.com/metaneutrons/knx-rs/commit/0616e0d71ef08bad113d74eee59f098e2e5c068b))
* **ci:** handle already-published crates in publish workflow ([7b54ec5](https://github.com/metaneutrons/knx-rs/commit/7b54ec56f27c6c9abe2941fc7a47894807b6e6ed))
* **ci:** release-please config for workspace-inherited versioning ([d20aa47](https://github.com/metaneutrons/knx-rs/commit/d20aa471a84941541525991adba97656fd4088b6))
* **ci:** set initial-version 0.1.0 for first release ([95923cc](https://github.com/metaneutrons/knx-rs/commit/95923ccffdf7cf7098eeaba0c2b44d3202b974c3))
* **ci:** update workflow crate names to knx-rs-* namespace ([db65590](https://github.com/metaneutrons/knx-rs/commit/db6559057c30c51421850dd70f8a2e8556c5fe2a))
* **ci:** use simple release type for workspace version updates ([b25b455](https://github.com/metaneutrons/knx-rs/commit/b25b4550727825b9a49fd54c5a2a2d3dfb6e4009))
* **core:** only short-encode group values that fit in 6 bits ([f303214](https://github.com/metaneutrons/knx-rs/commit/f303214a5d9fc8924bf41b0ad0f7e85c8338deb5))
* **core:** unify APCI masking and short-form APDU encoding ([dd79a05](https://github.com/metaneutrons/knx-rs/commit/dd79a05a468f6c45cbead6b418d4c6aaf940a1d6))
* **deps:** bump quick-xml to 0.41 to clear RUSTSEC-2026-0194/0195 ([#14](https://github.com/metaneutrons/knx-rs/issues/14)) ([7946825](https://github.com/metaneutrons/knx-rs/commit/7946825628cb00e6b544f725da69cf4091c85da6))
* **device:** add OT9 group object table so the app program sits at index 4 ([78eb063](https://github.com/metaneutrons/knx-rs/commit/78eb063587575db1471d269615daa1fff2bc34c1))
* **device:** correct app-layer parse offsets and dedup encoders ([5ef896b](https://github.com/metaneutrons/knx-rs/commit/5ef896bf05caea8dc5f57368132c3c78f37520c0))
* **device:** correct extended-property, memory-ext and ADC response wire bytes ([46afb28](https://github.com/metaneutrons/knx-rs/commit/46afb2875bd87e69238f989b3c29cad932b94e4e))
* **device:** correct master-reset erase codes, validity and response bytes ([a190fcd](https://github.com/metaneutrons/knx-rs/commit/a190fcd9258ad5373f05f30462e5903fc1f2d754))
* **device:** correct property index offset in A_PropertyExtDescription_Read ([2d5f319](https://github.com/metaneutrons/knx-rs/commit/2d5f3191b87552265a7e1cbff6693bae86262e7a))
* **device:** distinguish ext-property write return codes from AddressVoid ([59fb6bf](https://github.com/metaneutrons/knx-rs/commit/59fb6bfcb31c60e504e84c85a3df76195e2316b1))
* **device:** enforce write_enable on Property::write, minor cleanups ([585015e](https://github.com/metaneutrons/knx-rs/commit/585015ef18e3b116eb273b9888238fbf1e55dc84))
* **device:** gate A_SystemNetworkParameter_Read on operand + programming mode ([7586480](https://github.com/metaneutrons/knx-rs/commit/7586480343203862b34181ebb14c543a63108d76))
* **device:** gate connectionless services by destination address type ([3e61c4b](https://github.com/metaneutrons/knx-rs/commit/3e61c4b6205eec4f7a7f21f88dcf7339c8a520dd))
* **device:** gate group communication on the application program load state ([136665b](https://github.com/metaneutrons/knx-rs/commit/136665bbbd5b44912c1ce942f28a46fd2ddb2212))
* **device:** handle L_Data.con to clear group-object transmit state ([0ed5273](https://github.com/metaneutrons/knx-rs/commit/0ed5273b31522958b6ca903cfce6e00e4206ce9f))
* **device:** make a plain A_Restart drop the connection and flag the host ([0bc211c](https://github.com/metaneutrons/knx-rs/commit/0bc211cc19590c4f7ffd9b3f5c779f6a31e1a185))
* **device:** report table offset in Loading and serve live PID_ERROR_CODE ([08332f0](https://github.com/metaneutrons/knx-rs/commit/08332f0028d623d7e58acdf0009f6a676a96b5cb))
* **device:** stop BAU poll-loop hang and check memory bounds ([fb49610](https://github.com/metaneutrons/knx-rs/commit/fb496103277b5a01aaed738aba704cc1313781d9))
* **device:** validate restored table state; single-source object indices ([e6bf712](https://github.com/metaneutrons/knx-rs/commit/e6bf7129c7331f83061362e4199d7e3de2c62254))
* **docs:** clarify signing process in README for ETS key usage ([#25](https://github.com/metaneutrons/knx-rs/issues/25)) ([4f72caf](https://github.com/metaneutrons/knx-rs/commit/4f72caf16d1f86ca5b789700427204b2abcdbdc0))
* **docs:** drop removed doc_auto_cfg feature gate (breaks docs.rs) ([2894346](https://github.com/metaneutrons/knx-rs/commit/2894346727bee9b24d44f448dd7cf1535845a9e2))
* **ip:** SO_REUSEADDR, exact RoutingBusy pause, structured router errors ([1e8f75d](https://github.com/metaneutrons/knx-rs/commit/1e8f75d1f0af40c2c4b4a402f9fd18ccb8c5259c))
* **knx-prod:** flaky zip test — write output outside source dir ([51b9c21](https://github.com/metaneutrons/knx-rs/commit/51b9c2129c05229fd139c0155c87e513162e6ed7))
* **knxip:** validate device information DIBs ([#52](https://github.com/metaneutrons/knx-rs/issues/52)) ([627f625](https://github.com/metaneutrons/knx-rs/commit/627f6256a84edb5107c7681f7447f30ad96d3f01))
* **prod:** author — review fixes (document completeness, segment ref, escaping) ([f64bdbd](https://github.com/metaneutrons/knx-rs/commit/f64bdbd7171bb68947a7c83f08029afa1e2bf26b))
* **prod:** fail loud on malformed hash input ([67fd35b](https://github.com/metaneutrons/knx-rs/commit/67fd35b92efb88785a2b875a6a55b1bafde6be3b))
* **prod:** keep pipeline modules public ([4d01589](https://github.com/metaneutrons/knx-rs/commit/4d01589cac10ff363c0de2e6c7977f3f2ccd389f))
* **prod:** patch fingerprint across Catalog/Hardware, not just the app ([#19](https://github.com/metaneutrons/knx-rs/issues/19)) ([28f39ce](https://github.com/metaneutrons/knx-rs/commit/28f39ce6a47cdd58e065082dc9ddb95e3b9f38b3))
* **prod:** soften unsigned warning to "maybe not importable" ([#23](https://github.com/metaneutrons/knx-rs/issues/23)) ([2bbc19d](https://github.com/metaneutrons/knx-rs/commit/2bbc19dd951b5412d2ba1cc30d9019aad00d3b87))
* **tp:** correct extended-frame encoding and harden the receive path ([1e45370](https://github.com/metaneutrons/knx-rs/commit/1e453701b3241cbe38c04cffe732120c5f9f2274))


### Performance Improvements

* **device:** pre-size the ext-write-con response vec to its exact length ([13ad7ff](https://github.com/metaneutrons/knx-rs/commit/13ad7ffa030206ebd48d574de923304e912d7df5))


### Code Refactoring

* **core:** rename KnxIpError, add KNXnet/IP constants and builders ([517c90b](https://github.com/metaneutrons/knx-rs/commit/517c90bbdcb0c2b30e53da1eb35a6e3eff5b320e))

## [0.8.0](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.7.0...knx-rs-v0.8.0) (2026-07-14)


### Features

* **prod:** author by-name/suffix lookups for data-driven builders ([#41](https://github.com/metaneutrons/knx-rs/issues/41)) ([9810889](https://github.com/metaneutrons/knx-rs/commit/98108893a34223163357ba2bda390039c02fce8a))


### Bug Fixes

* **ci:** drop invalid cargo versioning-strategy from Dependabot config ([#34](https://github.com/metaneutrons/knx-rs/issues/34)) ([761f621](https://github.com/metaneutrons/knx-rs/commit/761f62135841842a2a0f7d12b123f737808908dd))
* **prod:** author — review fixes (document completeness, segment ref, escaping) ([f64bdbd](https://github.com/metaneutrons/knx-rs/commit/f64bdbd7171bb68947a7c83f08029afa1e2bf26b))

## [0.7.0](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.6.0...knx-rs-v0.7.0) (2026-07-13)


### Features

* **prod:** code-first ETS product XML authoring (author module + knxprod! DSL) ([#32](https://github.com/metaneutrons/knx-rs/issues/32)) ([5b7ffd0](https://github.com/metaneutrons/knx-rs/commit/5b7ffd02cca595eb610dcf5b43543503383fe219))

## [0.6.0](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.5.2...knx-rs-v0.6.0) (2026-07-13)


### Features

* **prod:** renumber ids to integers + validate for ETS import ([#29](https://github.com/metaneutrons/knx-rs/issues/29)) ([f4b0d1d](https://github.com/metaneutrons/knx-rs/commit/f4b0d1d42c9fb609d552ea5a003855d24a54d327))

## [0.5.2](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.5.1...knx-rs-v0.5.2) (2026-07-12)


### Bug Fixes

* **ci:** fix clippy manual-assert-eq warning and verify all targets in release-please ([#27](https://github.com/metaneutrons/knx-rs/issues/27)) ([0616e0d](https://github.com/metaneutrons/knx-rs/commit/0616e0d71ef08bad113d74eee59f098e2e5c068b))

## [0.5.1](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.5.0...knx-rs-v0.5.1) (2026-07-07)


### Bug Fixes

* **docs:** clarify signing process in README for ETS key usage ([#25](https://github.com/metaneutrons/knx-rs/issues/25)) ([4f72caf](https://github.com/metaneutrons/knx-rs/commit/4f72caf16d1f86ca5b789700427204b2abcdbdc0))

## [0.5.0](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.4.0...knx-rs-v0.5.0) (2026-07-05)


### Features

* **prod:** user-supplied-key .knxprod RSA signing ([#17](https://github.com/metaneutrons/knx-rs/issues/17)) ([5a1d84b](https://github.com/metaneutrons/knx-rs/commit/5a1d84b6721ddbffb4d2ed65a83f0ca3fe93824d))


### Bug Fixes

* **prod:** patch fingerprint across Catalog/Hardware, not just the app ([#19](https://github.com/metaneutrons/knx-rs/issues/19)) ([28f39ce](https://github.com/metaneutrons/knx-rs/commit/28f39ce6a47cdd58e065082dc9ddb95e3b9f38b3))
* **prod:** soften unsigned warning to "maybe not importable" ([#23](https://github.com/metaneutrons/knx-rs/issues/23)) ([2bbc19d](https://github.com/metaneutrons/knx-rs/commit/2bbc19dd951b5412d2ba1cc30d9019aad00d3b87))

## [0.4.0](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.3.2...knx-rs-v0.4.0) (2026-07-05)


### Features

* **device:** System-B conformance (unsecured) — decode fix + Tier-1/Tier-2 ([1e66ebe](https://github.com/metaneutrons/knx-rs/commit/1e66ebec35e53c6baff2b463f41c1f7898bb5ee9))

## [0.3.2](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.3.1...knx-rs-v0.3.2) (2026-07-05)


### Bug Fixes

* **deps:** bump quick-xml to 0.41 to clear RUSTSEC-2026-0194/0195 ([#14](https://github.com/metaneutrons/knx-rs/issues/14)) ([7946825](https://github.com/metaneutrons/knx-rs/commit/7946825628cb00e6b544f725da69cf4091c85da6))

## [0.3.1](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.3.0...knx-rs-v0.3.1) (2026-06-28)


### Bug Fixes

* **api:** restore 0.2 back-compat via deprecated shims ([2eb8cfc](https://github.com/metaneutrons/knx-rs/commit/2eb8cfc155d1f7c14b453a465c65e00cdc6930a9))
* **docs:** drop removed doc_auto_cfg feature gate (breaks docs.rs) ([2894346](https://github.com/metaneutrons/knx-rs/commit/2894346727bee9b24d44f448dd7cf1535845a9e2))
* **prod:** keep pipeline modules public ([4d01589](https://github.com/metaneutrons/knx-rs/commit/4d01589cac10ff363c0de2e6c7977f3f2ccd389f))

## [0.3.0](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.2.0...knx-rs-v0.3.0) (2026-06-28)


### ⚠ BREAKING CHANGES

* **core:** rename KnxIpError, add KNXnet/IP constants and builders

### Features

* **ip:** structured error variants and a Result alias ([4cded38](https://github.com/metaneutrons/knx-rs/commit/4cded3830eb8403e7f9af7f03bd5652db5282fec))


### Bug Fixes

* **ci:** correct publish order to respect dependency graph ([c7bc168](https://github.com/metaneutrons/knx-rs/commit/c7bc168ad5a8e24a95498477b42367e6fd51dd5a))
* **core:** only short-encode group values that fit in 6 bits ([f303214](https://github.com/metaneutrons/knx-rs/commit/f303214a5d9fc8924bf41b0ad0f7e85c8338deb5))
* **core:** unify APCI masking and short-form APDU encoding ([dd79a05](https://github.com/metaneutrons/knx-rs/commit/dd79a05a468f6c45cbead6b418d4c6aaf940a1d6))
* **device:** correct app-layer parse offsets and dedup encoders ([5ef896b](https://github.com/metaneutrons/knx-rs/commit/5ef896bf05caea8dc5f57368132c3c78f37520c0))
* **device:** stop BAU poll-loop hang and check memory bounds ([fb49610](https://github.com/metaneutrons/knx-rs/commit/fb496103277b5a01aaed738aba704cc1313781d9))
* **device:** validate restored table state; single-source object indices ([e6bf712](https://github.com/metaneutrons/knx-rs/commit/e6bf7129c7331f83061362e4199d7e3de2c62254))
* **ip:** SO_REUSEADDR, exact RoutingBusy pause, structured router errors ([1e8f75d](https://github.com/metaneutrons/knx-rs/commit/1e8f75d1f0af40c2c4b4a402f9fd18ccb8c5259c))
* **prod:** fail loud on malformed hash input ([67fd35b](https://github.com/metaneutrons/knx-rs/commit/67fd35b92efb88785a2b875a6a55b1bafde6be3b))
* **tp:** correct extended-frame encoding and harden the receive path ([1e45370](https://github.com/metaneutrons/knx-rs/commit/1e453701b3241cbe38c04cffe732120c5f9f2274))


### Code Refactoring

* **core:** rename KnxIpError, add KNXnet/IP constants and builders ([517c90b](https://github.com/metaneutrons/knx-rs/commit/517c90bbdcb0c2b30e53da1eb35a6e3eff5b320e))

## [0.2.0](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.1.1...knx-rs-v0.2.0) (2026-05-18)


### Features

* **ip:** object-safe KnxConnection, IPv6 support, source validation ([c57fa3c](https://github.com/metaneutrons/knx-rs/commit/c57fa3cd344ad65910efd0f81241515da04b369a))


### Bug Fixes

* **device:** enforce write_enable on Property::write, minor cleanups ([585015e](https://github.com/metaneutrons/knx-rs/commit/585015ef18e3b116eb273b9888238fbf1e55dc84))

## [0.1.1](https://github.com/metaneutrons/knx-rs/compare/knx-rs-v0.1.0...knx-rs-v0.1.1) (2026-05-01)


### Bug Fixes

* **ci:** add retry logic and longer wait for crates.io index propagation ([dac60fa](https://github.com/metaneutrons/knx-rs/commit/dac60faa9135d984057057da2ef09563597f1bda))

## 0.1.0 (2026-04-27)


### Features

* **examples:** demo client and ETS-programmable device ([85f59d5](https://github.com/metaneutrons/knx-rs/commit/85f59d50dec269ea8913fc11dd1025001c8deef7))
* **knx-core:** KNX protocol types, addresses, CEMI frames, and DPT conversions ([6a92231](https://github.com/metaneutrons/knx-rs/commit/6a92231e82c8cfc370477844f7a9f27e914b43e4))
* **knx-device:** KNX device stack with ETS programming support ([1241833](https://github.com/metaneutrons/knx-rs/commit/1241833835c64ca1ee7c5cc5c070ed51dce64251))
* **knx-ip:** async KNXnet/IP tunnel, router, discovery, and device server ([3f21b7f](https://github.com/metaneutrons/knx-rs/commit/3f21b7f54f8cd613456f8cb0be4fd43ad6b17ccc))
* **knx-prod:** cross-platform .knxprod generator with ETS hash verification ([aaa4fce](https://github.com/metaneutrons/knx-rs/commit/aaa4fced2903f4a3b6c6bd63e4c1dfef16e0a600))
* **knx-tp:** TP-UART data link layer for embedded targets ([de8cc73](https://github.com/metaneutrons/knx-rs/commit/de8cc7390090c783bba6fb4d73eaef170a496eb1))


### Bug Fixes

* add version to inter-crate path dependencies for crates.io ([893405e](https://github.com/metaneutrons/knx-rs/commit/893405e11f78f789829e94290e5a5a2dd1e1fdcf))
* **ci:** handle already-published crates in publish workflow ([7b54ec5](https://github.com/metaneutrons/knx-rs/commit/7b54ec56f27c6c9abe2941fc7a47894807b6e6ed))
* **ci:** release-please config for workspace-inherited versioning ([d20aa47](https://github.com/metaneutrons/knx-rs/commit/d20aa471a84941541525991adba97656fd4088b6))
* **ci:** set initial-version 0.1.0 for first release ([95923cc](https://github.com/metaneutrons/knx-rs/commit/95923ccffdf7cf7098eeaba0c2b44d3202b974c3))
* **ci:** update workflow crate names to knx-rs-* namespace ([db65590](https://github.com/metaneutrons/knx-rs/commit/db6559057c30c51421850dd70f8a2e8556c5fe2a))
* **ci:** use simple release type for workspace version updates ([b25b455](https://github.com/metaneutrons/knx-rs/commit/b25b4550727825b9a49fd54c5a2a2d3dfb6e4009))
* **knx-prod:** flaky zip test — write output outside source dir ([51b9c21](https://github.com/metaneutrons/knx-rs/commit/51b9c2129c05229fd139c0155c87e513162e6ed7))

## 0.1.0 (2026-04-26)


### Features

* **examples:** demo client and ETS-programmable device ([85f59d5](https://github.com/metaneutrons/knx-rs/commit/85f59d50dec269ea8913fc11dd1025001c8deef7))
* **knx-core:** KNX protocol types, addresses, CEMI frames, and DPT conversions ([6a92231](https://github.com/metaneutrons/knx-rs/commit/6a92231e82c8cfc370477844f7a9f27e914b43e4))
* **knx-device:** KNX device stack with ETS programming support ([1241833](https://github.com/metaneutrons/knx-rs/commit/1241833835c64ca1ee7c5cc5c070ed51dce64251))
* **knx-ip:** async KNXnet/IP tunnel, router, discovery, and device server ([3f21b7f](https://github.com/metaneutrons/knx-rs/commit/3f21b7f54f8cd613456f8cb0be4fd43ad6b17ccc))
* **knx-prod:** cross-platform .knxprod generator with ETS hash verification ([aaa4fce](https://github.com/metaneutrons/knx-rs/commit/aaa4fced2903f4a3b6c6bd63e4c1dfef16e0a600))
* **knx-tp:** TP-UART data link layer for embedded targets ([de8cc73](https://github.com/metaneutrons/knx-rs/commit/de8cc7390090c783bba6fb4d73eaef170a496eb1))


### Bug Fixes

* **ci:** release-please config for workspace-inherited versioning ([d20aa47](https://github.com/metaneutrons/knx-rs/commit/d20aa471a84941541525991adba97656fd4088b6))
* **ci:** set initial-version 0.1.0 for first release ([95923cc](https://github.com/metaneutrons/knx-rs/commit/95923ccffdf7cf7098eeaba0c2b44d3202b974c3))
* **ci:** use simple release type for workspace version updates ([b25b455](https://github.com/metaneutrons/knx-rs/commit/b25b4550727825b9a49fd54c5a2a2d3dfb6e4009))
