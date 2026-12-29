# Third-party notices

Spring Boot Tools is distributed under the MIT License (see `LICENSE`). It uses the following
third-party material:

## winc-plugin

The plugin communicates with Winc through the `winc-plugin` crate from
[DEEIX-AI/winc-plugins](https://github.com/DEEIX-AI/winc-plugins), pinned in `Cargo.toml` and
`Cargo.lock`.

```text
MIT License

Copyright (c) 2026 DEEIX-AI

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Spring Boot configuration metadata

`data/boot-properties.tsv` is adapted from the Spring Boot Tools plugin in
[arnaud-ritti/openidea-plugins](https://github.com/arnaud-ritti/openidea-plugins). That data is
generated from Spring Boot and Spring Cloud configuration metadata and distributed under the
MIT License.

```text
MIT License

Copyright (c) 2026 Arnaud Ritti

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Rust crates

The release binary links the Rust crates listed in `Cargo.lock` (including `regex`, `roxmltree`,
`serde_json`, `shlex`, `ureq`, `url` and `zip`). Their licenses are MIT, Apache-2.0 or BSD-style;
the license texts are available from the corresponding package archives on crates.io.
