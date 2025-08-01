## [0.9.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.8.3...v0.9.0) (2025-07-31)

### :sparkles: Features

* add Git LFS support for static library binaries ([90bbb6d](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/90bbb6dfbf1ff484b205d3bec7df5cac086c5caf)) by Vitali Tatarintev
* **chunker:** return language str instead of enum number literal from rust FFI ([653ce89](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/653ce89572d894a8261bf43546785d9a56b7aeeb)) by Tian Gao

### :bug: Fixes

* **ci:** remove target/ from cross-build artifacts to prevent 413 error ([f4264fa](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/f4264fa545f67ce4a7e76afac355d89c50394a03)) by Vitali Tatarintev

### :zap: Refactor

* **core:** replace match_info with range ([a1856a7](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/a1856a7fe0ed675013f3ec1755c23ef25746725d)) by michaelangeloio
* move cbindgen to workspace dependencies ([644b3f2](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/644b3f21e5c52257d5c232e90db2b75ff4e8ba96)) by Vitali Tatarintev

### :fast_forward: Performance

* **ts:** use smallvec for ts fqn resolution + unified types ([cf4c79e](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/cf4c79edef55b0c93e1181a60ac3577533a143b4)) by Michael Usachenko

### :repeat: Chore

* add fix all mise command ([e854144](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/e854144d0c03b130de180671f8013491fc212f8c)) by michaelangeloio
* **ci:** add release optimization for size and perf ([9983258](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/998325821cf9ede274e7131fb651049c5fe54182)) by Bohdan Parkhomchuk
* **deps:** add gitlab-xtasks verify-newlines ([c2ffc7d](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/c2ffc7d9290b92214e4891946ac344b13eedb833)) by Michael Angelo Rivera
* **deps:** update rust crate ast-grep-language to v0.39.2 ([06ec41b](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/06ec41b584221b7a26fb64db47776ec496003f00)) by GitLab Renovate Bot
* **deps:** update rust crate tokio to v1.47.0 ([90cabf8](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/90cabf8b08115f41615f431a1e352778854e526f)) by GitLab Renovate Bot
* **deps:** upgrade ast-grep ([6ff3555](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/6ff3555028de9c50466e766dc05fd4f613fb6db7)) by michaelangeloio
* **docs:** add common mise commands ([200957d](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/200957d392f6099e1adaaf6ed3d7bd1d2e19ffaa)) by michaelangeloio
* **references:** made partial resolution of reference targets language-specific ([056c9a3](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/056c9a31326df8d406abeb3d34a261aec836b066)) by Jonathan Shobrook

## [0.8.3](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.8.2...v0.8.3) (2025-07-29)

### :bug: Fixes

* **ts:** correct byte range was not being captured for aliased imports ([55a892d](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/55a892d6976f779d5b277f1820ae01b42c6c47f7)) by Michael Usachenko

### :repeat: Chore

* **deps:** update rust crate ast-grep-config to v0.39.2 ([494bea1](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/494bea159e0cd3b7b4e9b9815f6fa0330e221516)) by GitLab Renovate Bot
* **deps:** update rust crate toml to v0.9.3 ([df52b61](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/df52b6168b6bba076ed1d21cf6216934f87a6870)) by GitLab Renovate Bot
* **references:** refactored references data structure to accommodate ambiguous references ([8511fe3](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/8511fe34af5f126519998ade55acd41a6282b8ea)) by Jonathan Shobrook

## [0.8.2](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.8.1...v0.8.2) (2025-07-27)

### :bug: Fixes

* **py:** fixed scope detection for Python imports ([e3112b3](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/e3112b3073bf3253b8e42aed33620b81df67d16e)) by Jonathan Shobrook

## [0.8.1](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.8.0...v0.8.1) (2025-07-27)

### :bug: Fixes

* **py:** fixed imported symbol range ([da0cd32](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/da0cd32c8e7081694a05bcb87b0e2b9e6750927e)) by Jonathan Shobrook
* **ts:** fix typescript import range captures ([52f55a1](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/52f55a1ecb1d4b519d71367544726d3d1a573f7f)) by Michael Usachenko

## [0.8.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.7.0...v0.8.0) (2025-07-26)

### :sparkles: Features

* **chunker:** expose error message for easier debugging ([cc1cf8a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/cc1cf8a2b5b082dff62db6bc7a22c489bf254752)) by Pam Artiaga
* **csharp:** do not consider namespace a definition, consider file namespace a scope ([23f0c99](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/23f0c99f4c1121e26f5545a9c7d76f4b5a7eac3b)) by Bohdan Parkhomchuk
* **go-bindings:** add Length to Chunk struct ([b6c46c2](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/b6c46c291ee60cab9b08649803403dd3c2540918)) by Vitali Tatarintev
* **parser:** add ReferenceType to ReferenceInfo ([9914e38](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/9914e38710d3a8f96305fbfd010e9da3a2a6b389)) by Jean-Gabriel Doyon
* **parser:** added generic references data structure ([fd32d80](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/fd32d80c2ea0b10066f2380582e4e75311acd084)) by Jonathan Shobrook
* **ts:** import parsing for typescript and javascript ([6898645](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/689864540eb087081826fb2b8dc19c7da681eee0)) by Michael Usachenko

### :bug: Fixes

* **kotlin:** ignore Kotlin lambdas that can't be called ([bcb03ef](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/bcb03ef719752cdfb8b999cdb660ee2b56506940)) by Jean-Gabriel Doyon

### :repeat: Chore

* **deps:** bump dependencies + bump xtasks ([84b2e5a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/84b2e5ab8b69093cf6ab5e43259ac6a9d85326ec)) by Michael Usachenko
* **ts:** move typescript to iterative fqn resolution for better performance ([d77577d](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/d77577d6aba8bb5411baa4cffed48305d9d108e9)) by Michael Usachenko

## [0.7.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.6.0...v0.7.0) (2025-07-21)

### :sparkles: Features

* **chunker:** add go bindings ([fc0b193](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/fc0b193f8dbee9736aed2cb809091944b8003617)) by James Fargher
* **chunker:** add multi-file chunking ([6c9ccd3](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/6c9ccd38898fb2abd41f8112b9e3cdf1cd3b1aea)) by James Fargher
* **ci:** add cross-compilation and precompiled binaries for Go bindings ([4d89ea9](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/4d89ea983c528fedebb9f433821125796a4ba0ad)) by Vitali Tatarintev
* **java:** support Java imports ([766e0e2](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/766e0e2d056a01db38a1756a3faf84e157a53d62)) by Jean-Gabriel Doyon
* **java:** use Java full import as path and identifier ([82162f4](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/82162f445f30d2d4eb39d5fd24f569c7fdff144a)) by Jean-Gabriel Doyon
* **kotlin:** explicit Kotlin class types and remove function and property extensions ([cfe7a5d](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/cfe7a5dad49ece5c5a24a75c61cc136d408a4538)) by Jean-Gabriel Doyon
* **kotlin:** parse Kotlin imports ([a91b1d2](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/a91b1d285cea061ecd58f4cfee526c8fe754ec01)) by Jean-Gabriel Doyon

### :repeat: Chore

* **py:** performance improvements, created types.rs file ([6f31e51](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/6f31e51d15ecd6789adb1b61438b62cfb76cc435)) by Jonathan Shobrook

## [0.6.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.5.0...v0.6.0) (2025-07-08)

### :sparkles: Features

* **ts:** add named call expression to definitions ([0fc0b95](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/0fc0b95d29c450986e223753a5e77581b157e550)) by John Smith

### :repeat: Chore

* **deps:** update rust crate reqwest to v0.12.21 ([5762e1a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/5762e1adcb1adb0daa7e7e3f8d3b7a0942daacb2)) by GitLab Renovate Bot

## [0.5.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.4.0...v0.5.0) (2025-06-30)

### :sparkles: Features

* **csharp:** additional definitions support ([d4fe85d](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/d4fe85d44f5c3abcdda39b5c5c6cabb3d33797ed)) by Bohdan Parkhomchuk
* **releases:** include chore and other types in changelog ([150ecb1](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/150ecb1fff71f98b9175aaa59ebcbe56b8d0621d)) by John Smith

### :bug: Fixes

* **ci:** disable toolchain auto update during release ([c87eb3c](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/c87eb3c0647abea155096bbc429d2c69581bede3)) by John Smith

### :repeat: Chore

* cargo edition bump to 2024, and related linting, clippy fixes ([a4867a8](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/a4867a8a8ed0955d7624096ab5d9ca520b51f97b)) by Michael Usachenko
* **deps:** fix lint for rust 1.88 ([b903eb5](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/b903eb51f19b801f2dbaf745c2301d6dd699f14e)) by Bohdan Parkhomchuk

# [0.4.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.3.0...v0.4.0) (2025-06-26)


### Features

* **ci:** run builds on large runner ([0ffe4bc](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/0ffe4bcb3a6e4c64d6f886d6acc9afd98ba5efe0)) by Bohdan Parkhomchuk
* **java:** support Java callable lambdas ([3b4ffbd](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/3b4ffbdbbfc30490057a6d981400f576c497c539)) by Jean-Gabriel Doyon
* **kotlin:** add Kotlin lambdas support ([7e6e578](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/7e6e57866428a98d40a7eb9e0bf77de234508909)) by Jean-Gabriel Doyon
* **parser:** expose supported extensions method ([c939d66](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/c939d66409e3a7c0eda953e518dc0de962e5809f)) by Jean-Gabriel Doyon
* **py:** added parsing for Python imports ([305cf7c](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/305cf7cfbef4e9d09b2efb754d8b04eada1c8e71)) by Jonathan Shobrook

# [0.3.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.2.0...v0.3.0) (2025-06-23)


### Bug Fixes

* **changelog:** use shortHash in commit links and add newline ([68b9ac7](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/68b9ac7f373cfc4a2c8e375743365fc8d7c7a2d8)) by michaelangeloio
* **csharp:** benches, tests and fixes ([c4373b2](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/c4373b265863740b922612c6c1cf272037487f00)) by Bohdan Parkhomchuk
* **releases:** release prepare script ([0ff4d60](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/0ff4d60261f6a5f1d1b6caa0b600b74c7b6e1be1)) by Michael Angelo Rivera


### Features

* **chunker:** add language to chunks ([2051a7c](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/2051a7c442fe81ce03caca5f53050aa6e85d7226)) by James Fargher
* **java:** parse Java callable definitions ([80429aa](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/80429aa272ad838e1de3cd7edfcbf9be0027c7c7)) by Jean-Gabriel Doyon
* **kotlin:** differentiate annotation, enum and interface in Kotlin ([1287995](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/1287995a793efa3186ecbb911d6e1191f236c197)) by Jean-Gabriel Doyon
* **parser:** setup initial import generics ([f388495](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/f3884950406d7db55e175a4a7371ed84ea14c09c)) by Jonathan Shobrook
* **release:** add slackbot integration ([670bad0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/670bad0020cb2c9eb7be02d419253d61462253cd)) by Michael Angelo Rivera

# [0.3.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.2.0...v0.3.0) (2025-06-20)


### Features

* **kotlin:** differentiate annotation, enum and interface in Kotlin ([1287995a793efa3186ecbb911d6e1191f236c197](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/1287995a793efa3186ecbb911d6e1191f236c197)) by Jean-Gabriel Doyon* **release:** add slackbot integration ([670bad0020cb2c9eb7be02d419253d61462253cd](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/670bad0020cb2c9eb7be02d419253d61462253cd)) by Michael Angelo Rivera

# [0.2.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.1.0...v0.2.0) (2025-06-20)


### Bug Fixes

* **ci:** add artifact fetcher to combine benchmark results ([4fe6c2a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/4fe6c2a2716dc2a8f3d328844c014a8367ec25b3))
* **ruby:** expand FQN ranges to cover full definitions ([754870a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/754870a9712e6a4c4e7120783144c08fd8d9c6bc))


### Features

* **chunker:** initial code parsing chunker ([b2c087c](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/b2c087cd1f97e3a9cdac706e482a14d96933a5fa))
* **csharp:** add C# definitions ([7ce83c7](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/7ce83c7c3a03e65264b22f96286c7de76abc1616))
* **js:** implement JS definitions ([4704f70](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/4704f700d7b493364fcc255028d6c418fe2ff4ee))
* **kotlin:** add Kotlin definitions ([f2afb0a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/f2afb0aae1273404677e9136262b6b301e33df0b))
* **parser:** setup initial library ([dc112e1](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/dc112e19a6442a04e52cbf55b308d1cabfb5316e))
* **py:** added parsing for Python definitions ([fbdffcf](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/fbdffcfe1f5c8eff09ab1f906688a13712894641))
* **ruby:** implement ruby definitions ([99d241b](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/99d241b530f21a12c21056bd5b8cb7d165a431fc))
* **ts:** support for TS specific definitions + TS tests ([68e1781](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/68e1781c606c64180a394090cff500480a34282c))
* **ts:** use ast-grep TS parser for both JS and TS ([b18e6e0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/b18e6e0d2ef92898cab9b1c6e1231a65a177f4dc))
* **xtask:** add flag to skip setting a stable toolchain ([a4f8213](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/a4f821364f6669263c1c5569bbab909eb14684aa))

# [0.2.0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/compare/v0.1.0...v0.2.0) (2025-06-19)


### Bug Fixes

* **ci:** add artifact fetcher to combine benchmark results ([4fe6c2a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/4fe6c2a2716dc2a8f3d328844c014a8367ec25b3))
* **ruby:** expand FQN ranges to cover full definitions ([754870a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/754870a9712e6a4c4e7120783144c08fd8d9c6bc))


### Features

* **chunker:** initial code parsing chunker ([b2c087c](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/b2c087cd1f97e3a9cdac706e482a14d96933a5fa))
* **js:** implement JS definitions ([4704f70](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/4704f700d7b493364fcc255028d6c418fe2ff4ee))
* **kotlin:** add Kotlin definitions ([f2afb0a](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/f2afb0aae1273404677e9136262b6b301e33df0b))
* **parser:** setup initial library ([dc112e1](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/dc112e19a6442a04e52cbf55b308d1cabfb5316e))
* **py:** added parsing for Python definitions ([fbdffcf](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/fbdffcfe1f5c8eff09ab1f906688a13712894641))
* **ruby:** implement ruby definitions ([99d241b](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/99d241b530f21a12c21056bd5b8cb7d165a431fc))
* **ts:** support for TS specific definitions + TS tests ([68e1781](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/68e1781c606c64180a394090cff500480a34282c))
* **ts:** use ast-grep TS parser for both JS and TS ([b18e6e0](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/b18e6e0d2ef92898cab9b1c6e1231a65a177f4dc))
* **xtask:** add flag to skip setting a stable toolchain ([a4f8213](https://gitlab.com/gitlab-org/rust/gitlab-code-parser/commit/a4f821364f6669263c1c5569bbab909eb14684aa))
