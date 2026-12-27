# Third-party notices

RentnerPDF is MIT-licensed (see [LICENSE](LICENSE)). `@rentnerkev/pdf` ships this notice, the Noto Sans files, the substitute fonts of the PDF viewer and the WebAssembly engine. The native platform packages ship this notice and their respective native engine. The engines include Tailwind's default theme, hyphenation patterns, the dictionary of Brotli, the EN 16931 code lists, tables derived from the e-invoice XML schemas and the sRGB ICC profiles of PDF/A output intents. Each third-party component is distributed under its own license.

Each engine tarball includes its build profile, enabled features and the license for the embedded ICC profiles.

RentnerPDF's PDF reader, serializer, DEFLATE codec, interpreter geometry, image decoders and PDF output are maintained in `core/src/` under the project's [MIT license](LICENSE). The PDF output is adapted from krilla 0.8.2 (MIT OR Apache-2.0, Copyright (c) 2024 Laurenz Stampfl): it keeps krilla's drawing interface, validation rules, content hashing and font embedding on RentnerPDF's own writer and geometry. [krilla's license](#pdf-output-adapted-from-krilla) The writer's formatting of PDF reals adapts the `f32` path of Ryū (Apache-2.0 OR BSL-1.0, Copyright 2018 Ulf Adams). [Ryū's license](#real-number-formatting-adapted-from-ryu) Its hash maps use FxHash, adapted from `rustc-hash` (Apache-2.0 OR MIT, The Rust Project Developers). [rustc-hash's license](#fxhash-adapted-from-rustc-hash) Its SFNT font reader follows the table reading of fontations' `read-fonts` 0.41 and the font attributes, TrueType outlines, font variations and metrics of `skrifa` 0.44 (MIT OR Apache-2.0, Copyright (c) 2019 Fontations Developers). [fontations' license](#font-reading-adapted-from-fontations)

The PDF interpreter of the native letterhead redraw is maintained in `core/src/interpreter/` under the project's MIT license. It is adapted from Hayro (MIT OR Apache-2.0, Copyright (c) The Hayro Authors). [Hayro's license](#pdf-interpreter-adapted-from-hayro)

## PDF interpreter adapted from Hayro

The PDF interpreter in `core/src/interpreter/` is adapted from [Hayro](https://github.com/LaurenzV/hayro/tree/3f3825c3e50bb41ed6ec6c3f4b6007978bd13def) (`hayro-interpret`, `hayro-syntax` and `hayro-font`), its CMap parser and image codecs from the Hayro crates `hayro-cmap` 0.1.2, `hayro-postscript` 0.2.0, `hayro-ccitt` 0.6.0, `hayro-jbig2` 0.5.0 and `hayro-jpeg2000` 0.6.0. They are distributed under MIT OR Apache-2.0. The native PDF/A and PDF/UA letterhead redraw interprets the letterhead page with it. Its typed object views read through the document index, page tree and stream filters of `pdf`, which the ordinary importer uses too. RentnerPDF uses it under the MIT license:

```text
Copyright (c) The Hayro Authors

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies
of the Software, and to permit persons to whom the Software is furnished to do
so, subject to the following conditions:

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

## PDF output adapted from krilla

The PDF output in `pdf` (documents, drawing, fonts, tagging, navigation, forms, embedded files, metadata and validation) is adapted from [krilla 0.8.2](https://github.com/LaurenzV/krilla/tree/e750d27eeb5c5f2ce534209fd90b3206c522d39e), which is distributed under MIT OR Apache-2.0. RentnerPDF uses it under the MIT license:

```text
MIT License

Copyright (c) 2024 Laurenz Stampfl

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

## Real-number formatting adapted from ryu

The shortest round-trip formatting of PDF reals in `pdf` (`core/src/pdf/writer/real.rs`) adapts the `f32` path of [Ryū](https://github.com/ulfjack/ryu) by Ulf Adams, as ported to Rust in the [`ryu`](https://github.com/dtolnay/ryu) crate 1.0.23 by David Tolnay. Both are distributed under Apache-2.0 OR BSL-1.0. RentnerPDF uses it under the Boost Software License 1.0:

```text
Copyright 2018 Ulf Adams

Boost Software License - Version 1.0 - August 17th, 2003

Permission is hereby granted, free of charge, to any person or organization
obtaining a copy of the software and accompanying documentation covered by
this license (the "Software") to use, reproduce, display, distribute,
execute, and transmit the Software, and to prepare derivative works of the
Software, and to permit third-parties to whom the Software is furnished to
do so, all subject to the following:

The copyright notices in the Software and this entire statement, including
the above license grant, this restriction and the following disclaimer,
must be included in all copies of the Software, in whole or in part, and
all derivative works of the Software, unless such copies or derivative
works are solely in the form of machine-executable object code generated by
a source language processor.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE, TITLE AND NON-INFRINGEMENT. IN NO EVENT
SHALL THE COPYRIGHT HOLDERS OR ANYONE DISTRIBUTING THE SOFTWARE BE LIABLE
FOR ANY DAMAGES OR OTHER LIABILITY, WHETHER IN CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## FxHash adapted from rustc-hash

The hash maps of `pdf` and `interpreter` use the shared FxHash implementation (`core/src/hash/fx.rs`), adapted from [`rustc-hash`](https://github.com/rust-lang/rustc-hash) 2.1.4, which is distributed under Apache-2.0 OR MIT. RentnerPDF uses it under the MIT license:

```text
Copyright (c) The Rust Project Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## Brotli dictionary

The decoder for WOFF2 fonts in `core/src/brotli/` is written for RentnerPDF after [RFC 7932](https://www.rfc-editor.org/rfc/rfc7932). The dictionary of the format (`core/assets/brotli/dictionary.bin`) and its word transforms come from [Brotli](https://github.com/google/brotli), which is distributed under the MIT license:

```text
Copyright (c) 2009, 2010, 2013-2016 by the Brotli Authors.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.  IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## Font reading adapted from fontations

The SFNT font reader (`core/src/fonts/sfnt.rs` and `core/src/fonts/sfnt/`) adapts the table reading of [fontations](https://github.com/googlefonts/fontations)' `read-fonts` 0.41 and the font attributes of `skrifa` 0.44, including the standard Macintosh glyph names and the Mac Roman mapping. Its TrueType outlines, font variations and metrics adapt `skrifa` 0.44 with the `read-fonts` tables they read and the fixed-point arithmetic of `font-types`: the unhinted outline loader and its path conversion (`core/src/fonts/sfnt/outline.rs`, with the pen interface in `core/src/fonts/pen.rs`), `glyf` and `loca` (`core/src/fonts/sfnt/glyf.rs`), `gvar` with its interpolation of untouched points (`core/src/fonts/sfnt/gvar.rs`), `fvar` and `avar` locations (`core/src/fonts/sfnt/fvar.rs`, `core/src/fonts/sfnt/avar.rs`), item variation stores and delta-set index maps (`core/src/fonts/sfnt/variations.rs`), `HVAR` and `MVAR` (`core/src/fonts/sfnt/hvar.rs`, `core/src/fonts/sfnt/mvar.rs`), global and glyph metrics (`core/src/fonts/sfnt/metrics.rs`, with side bearings in `core/src/fonts/sfnt/hmtx.rs`) and the 16.16, 2.14 and 26.6 fixed-point types (`core/src/fonts/sfnt/fixed.rs`). Fontations is distributed under MIT OR Apache-2.0. RentnerPDF uses it under the MIT license:

```text
Copyright (c) 2019 Fontations Developers

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

The PostScript font reader (`core/src/fonts/ps.rs` and `core/src/fonts/ps/`) adapts CFF and Type 1 reading, charstring evaluation, and the standard CFF strings, encodings and charsets from `read-fonts` 0.41, plus unhinted CFF and CFF2 outlines from `skrifa` 0.44. The pen in `core/src/fonts/pen.rs` follows the `OutlinePen` interface.

The TrueType instruction interpreter uses the hint-dependent font names and instruction-table fingerprints listed by fontations in `skrifa` 0.44.

The bitmap and SVG glyph readers (`core/src/fonts/sfnt/bitmap.rs` and `core/src/fonts/sfnt/svg.rs`) adapt the corresponding tables from `read-fonts` 0.41 and the bitmap strike selection and placement from `skrifa` 0.44.

The colour glyph reader (`core/src/pdf/text/colr/`) follows COLR and CPAL table reading from `read-fonts` 0.41 and paint traversal, variation resolution and gradient normalization from `skrifa` 0.44.

## Unicode character data and segmentation

The engines embed tables generated from the [Unicode 18.0.0 Character Database](https://www.unicode.org/Public/18.0.0/ucd/) under Unicode License V3.

The engines use adapted ICU4X 2.4.0 segmentation code and tables. The Thai, Lao, Khmer and Myanmar dictionaries are derived from ICU word break data. [ICU4X source](https://github.com/unicode-org/icu4x/tree/031d9e89f6a3fd26a14491e090729d46094328fd) · [Dictionary sources](https://github.com/unicode-org/icu/tree/release-79.1rc/icu4c/source/data/brkitr/dictionaries)

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2026 Unicode, Inc.
Copyright © 2020-2024 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```

Portions of ICU4X may have been adapted from ICU4C and/or ICU4J.
ICU 1.8.1 to ICU 57.1 © 1995-2016 International Business Machines Corporation and others.

Thai dictionary copyright © 2006-2015 International Business Machines Corporation, Apple Inc. and others.
Khmer dictionary copyright © 2011-2015 International Business Machines Corporation and others.
Both dictionaries also carry copyright © 2016 and later Unicode, Inc. and others.

### Lao word break dictionary data

```text
Copyright (C) 2016 and later: Unicode, Inc. and others.
License & terms of use: http://www.unicode.org/copyright.html
Copyright (c) 2015 International Business Machines Corporation
and others. All Rights Reserved.

Project: https://github.com/rober42539/lao-dictionary
Dictionary: https://github.com/rober42539/lao-dictionary/laodict.txt
License: https://github.com/rober42539/lao-dictionary/LICENSE.txt
(copied below)

This file is derived from the above dictionary version of Nov 22, 2020

Copyright (C) 2013 Brian Eugene Wilson, Robert Martin Campbell.
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

Redistributions of source code must retain the above copyright notice, this
list of conditions and the following disclaimer. Redistributions in binary
form must reproduce the above copyright notice, this list of conditions and
the following disclaimer in the documentation and/or other materials
provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS
FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE
COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT,
INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION)
HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT,
STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED
OF THE POSSIBILITY OF SUCH DAMAGE.
```

### Burmese word break dictionary data

```text
Copyright (C) 2016 and later: Unicode, Inc. and others.
Copyright (c) 2015 International Business Machines Corporation and others.
Copyright (c) 2014 International Business Machines Corporation
and others. All Rights Reserved.

This list is part of a project hosted at:
  github.com/kanyawtech/myanmar-karen-word-lists

Copyright (c) 2013, LeRoy Benjamin Sharon
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met: Redistributions of source code must retain the above
copyright notice, this list of conditions and the following
disclaimer. Redistributions in binary form must reproduce the
above copyright notice, this list of conditions and the following
disclaimer in the documentation and/or other materials provided
with the distribution.

  Neither the name Myanmar Karen Word Lists, nor the names of its
  contributors may be used to endorse or promote products derived
  from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND
CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES,
INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS
BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED
TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR
TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF
THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
SUCH DAMAGE.
```

## Universal Shaping Engine categories from HarfBuzz

The categories of the Universal Shaping Engine in `core/src/text/shaper/unicode_data.rs` are generated by `scripts/generate-shaping-data.ts` with the rules of HarfBuzz's [`src/gen-use-table.py`](https://github.com/harfbuzz/harfbuzz/blob/ce1ecd7c08210383bd5f92da0374418db27c2a6c/src/gen-use-table.py) from the Unicode data above and Microsoft's overrides in HarfBuzz's [`src/ms-use`](https://github.com/harfbuzz/harfbuzz/tree/cdbe72ca8bf2c077e91ae10c4e428e1183d7d5ec/src/ms-use). The syllable grammar in `core/src/text/shaper/universal.rs` follows HarfBuzz's `hb-ot-shaper-use-machine.rl`. HarfBuzz is distributed under the "Old MIT" license:

```text
Copyright © 2010-2022  Google, Inc.
Copyright © 2015-2020  Ebrahim Byagowi
Copyright © 2019,2020  Facebook, Inc.
Copyright © 2012,2015  Mozilla Foundation
Copyright © 2011  Codethink Limited
Copyright © 2008,2010  Nokia Corporation and/or its subsidiary(-ies)
Copyright © 2009  Keith Stribley
Copyright © 2011  Martin Hosken and SIL International
Copyright © 2007  Chris Wilson
Copyright © 2005,2006,2020,2021,2022,2023  Behdad Esfahbod
Copyright © 2004,2007,2008,2009,2010,2013,2021,2022,2023  Red Hat, Inc.
Copyright © 1998-2005  David Turner and Werner Lemberg
Copyright © 2016  Igalia S.L.
Copyright © 2022  Matthias Clasen
Copyright © 2018,2021  Khaled Hosny
Copyright © 2018,2019,2020  Adobe, Inc
Copyright © 2013-2015  Alexei Podtelezhnikov

Permission is hereby granted, without written agreement and without
license or royalty fees, to use, copy, modify, and distribute this
software and its documentation for any purpose, provided that the
above copyright notice and the following two paragraphs appear in
all copies of this software.

IN NO EVENT SHALL THE COPYRIGHT HOLDER BE LIABLE TO ANY PARTY FOR
DIRECT, INDIRECT, SPECIAL, INCIDENTAL, OR CONSEQUENTIAL DAMAGES
ARISING OUT OF THE USE OF THIS SOFTWARE AND ITS DOCUMENTATION, EVEN
IF THE COPYRIGHT HOLDER HAS BEEN ADVISED OF THE POSSIBILITY OF SUCH
DAMAGE.

THE COPYRIGHT HOLDER SPECIFICALLY DISCLAIMS ANY WARRANTIES, INCLUDING,
BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS FOR A PARTICULAR PURPOSE.  THE SOFTWARE PROVIDED HEREUNDER IS
ON AN "AS IS" BASIS, AND THE COPYRIGHT HOLDER HAS NO OBLIGATION TO
PROVIDE MAINTENANCE, SUPPORT, UPDATES, ENHANCEMENTS, OR MODIFICATIONS.
```

## E-invoice XML schema structure from UN/CEFACT and OASIS

The schema check of the e-invoice validation uses tables in `core/src/invoice/validate/structure/` (`cii.rs`, `ubl.rs` and `words.rs`). `scripts/generate-invoice-schemas.ts` derives them from the XML schemas in the [KoSIT XRechnung configuration 3.0.2 (2026-08-31)](https://github.com/itplr-kosit/validator-configuration-xrechnung/releases/tag/v2026-08-31): the element names, their order and number, the attributes and the value types. The tables keep none of the schemas' annotations or documentation. Each generated file names its source schemas and repeats their notices.

| Tables   | Source schemas                                                                                       | Copyright                         |
| -------- | ---------------------------------------------------------------------------------------------------- | --------------------------------- |
| `cii.rs` | UN/CEFACT Cross Industry Invoice D16B (`resources/cii/16b/xsd/`)                                     | UN/CEFACT (2016)                  |
| `ubl.rs` | OASIS UBL 2.1 Invoice and CreditNote (`resources/ubl/2.1/xsd/`), including the UN/CEFACT CCTS module | OASIS Open 2013, UN/CEFACT (2006) |

The schemas are distributed under these terms:

```text
Copyright (C) UN/CEFACT (2016). All Rights Reserved.
Copyright (C) UN/CEFACT (2006). All Rights Reserved.

This document and translations of it may be copied and furnished to others,
and derivative works that comment on or otherwise explain it or assist in its
implementation may be prepared, copied, published and distributed, in whole or
in part, without restriction of any kind, provided that the above copyright
notice and this paragraph are included on all such copies and derivative
works. However, this document itself may not be modified in any way, such as
by removing the copyright notice or references to UN/CEFACT, except as needed for
the purpose of developing UN/CEFACT specifications, in which case the procedures
for copyrights defined in the UN/CEFACT Intellectual Property Rights document
must be followed, or as required to translate it into languages other than
English. The limited permissions granted above are perpetual and will not be
revoked by UN/CEFACT or its successors or assigns. This document and the
information contained herein is provided on an "AS IS" basis and UN/CEFACT
DISCLAIMS ALL WARRANTIES, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY
WARRANTY THAT THE USE OF THE INFORMATION HEREIN WILL NOT INFRINGE ANY RIGHTS OR
ANY IMPLIED WARRANTIES OF MERCHANTABILITY OR FITNESS FOR A PARTICULAR PURPOSE.
```

```text
Copyright (c) OASIS Open 2013. All Rights Reserved.

This document and translations of it may be copied and furnished to others,
and derivative works that comment on or otherwise explain it or assist in its
implementation may be prepared, copied, published and distributed, in whole or
in part, without restriction of any kind, provided that the above copyright
notice and this paragraph are included on all such copies and derivative
works. However, this document itself may not be modified in any way, such as
by removing the copyright notice or references to OASIS, except as needed for
the purpose of developing OASIS specifications, in which case the procedures
for copyrights defined in the OASIS Intellectual Property Rights document
must be followed, or as required to translate it into languages other than
English. The limited permissions granted above are perpetual and will not be
revoked by OASIS or its successors or assigns. This document and the
information contained herein is provided on an "AS IS" basis and OASIS
DISCLAIMS ALL WARRANTIES, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY
WARRANTY THAT THE USE OF THE INFORMATION HEREIN WILL NOT INFRINGE ANY RIGHTS OR
ANY IMPLIED WARRANTIES OF MERCHANTABILITY OR FITNESS FOR A PARTICULAR PURPOSE.
```

## Noto Sans

The default font family (D-21), shipped as unmodified files in `dist/fonts/` (source: `web/src/fonts/`) and registered unless `createEngine({ defaultFont: false })` is used.

| Item      | Value                                                                                                                                                                       |
| --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Files     | `NotoSans-Regular.ttf`, `NotoSans-Bold.ttf`, `NotoSans-Italic.ttf`, `NotoSans-BoldItalic.ttf` (unhinted TTF, version 2.015)                                                 |
| Copyright | Copyright 2022 The Noto Project Authors (https://github.com/notofonts/latin-greek-cyrillic)                                                                                 |
| License   | SIL Open Font License, Version 1.1; full text in `dist/fonts/OFL.txt`                                                                                                       |
| Source    | [notofonts/notofonts.github.io](https://github.com/notofonts/notofonts.github.io) at commit `7a35fe3411ec512a8a0ed9f9e7ace74a24ea3444`, path `fonts/NotoSans/unhinted/ttf/` |
| Integrity | Download URLs and SHA-256 hashes in `dist/fonts/sources.json`; the test suite verifies them                                                                                 |

"Noto" is a trademark of Google LLC. The fonts are bundled unmodified; PDFs embed subsets of them, which the OFL permits for documents created with the fonts.

## Standard font substitutes

The PDF viewer draws text in the 14 standard PDF fonts that a PDF does not embed with these Type 1 fonts. They ship as unmodified files next to the Noto Sans files in `dist/fonts/` (source: `web/src/fonts/`), and the viewer loads them only when a page uses them.

| Item      | Value                                                                                                                                                                                               |
| --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Files     | `FoxitSans*.pfb`, `FoxitSerif*.pfb`, `FoxitFixed*.pfb` (regular, bold, italic, bold italic), `FoxitSymbol.pfb`, `FoxitDingbats.pfb`                                                                 |
| Copyright | Copyright 2014 PDFium Authors; original code copyright 2014 Foxit Software Inc.                                                                                                                     |
| License   | BSD-style license of PDFium, below; full text in `dist/fonts/LICENSE_FOXIT`                                                                                                                         |
| Source    | Extracted from [PDFium](https://pdfium.googlesource.com/pdfium/), as vendored by [Hayro](https://github.com/LaurenzV/hayro) at commit `3edadef18b22fa36c9e836306beac99282fa1ff7` (hayro-font 0.6.0) |
| Integrity | Download URLs and SHA-256 hashes in `dist/fonts/foxit-sources.json`; the test suite verifies them                                                                                                   |

```text
Copyright 2014 PDFium Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * Neither the name of Google Inc. nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Tailwind CSS default theme

`core/assets/theme/tailwind-theme.css` is Tailwind CSS v4.3.5's `theme.css`, embedded unchanged in the engine as RentnerPDF's built-in default theme (D-22).

Source: <https://github.com/tailwindlabs/tailwindcss>

```text
MIT License

Copyright (c) Tailwind Labs, Inc.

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

## Hyphenation patterns

The engine builds its Knuth–Liang tries from the unmodified hyph-utf8 files in `core/assets/hyphenation/`. The default build embeds patterns for five languages under their respective licenses. [hyph-utf8 project](https://www.hyphenation.org/tex), [pattern files used by hypher 0.1.8](https://github.com/typst/hypher/tree/d81cc506416bffef2a75ee2dc969d4b41bc36613/patterns)

| Language                   | Pattern file       | Copyright                                                                    | License                               |
| -------------------------- | ------------------ | ---------------------------------------------------------------------------- | ------------------------------------- |
| German (reformed spelling) | `hyph-de-1996.tex` | Copyright (c) 2013-2024 Deutschsprachige Trennmustermannschaft               | MIT                                   |
| English (American)         | `hyph-en-us.tex`   | Copyright (C) 1990, 2004, 2005 Gerard D.C. Kuiken                            | Notice below                          |
| Spanish                    | `hyph-es.tex`      | Copyright (C) 1993, 1997 Javier Bezos, 2001-2019 Javier Bezos, CervanTeX     | MIT                                   |
| French                     | `hyph-fr.tex`      | Copyright (C) 1994-2002 Daniel Flipo, Bernard Gaulle, 2016 Arthur Reutenauer | MIT                                   |
| Italian                    | `hyph-it.tex`      | Copyright (C) 2008-2011 Claudio Beccari                                      | MIT (the file offers LPPL 1.3 or MIT) |

The English patterns carry this notice:

```text
Copying and distribution of this file, with or without modification,
are permitted in any medium without royalty provided the copyright
notice and this notice are preserved.
```

The MIT license of the other patterns:

```text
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

The optional Cargo feature `hyphenation-dutch` builds and embeds `hyph-nl.tex` (Copyright (C) 1996 Piet Tutelaers, [LPPL version 1 or later](https://www.latex-project.org/lppl/)). The npm packages embed the five default languages.

## sRGB ICC profiles

PDF/A output (`standard="pdf-a-…"`, Phase 5) embeds an sRGB ICC profile as its output intent and for its colors. The `pdf` module compiles the profiles (`core/assets/icc/`) into the engine: `sRGB-v4.icc` (PDF 1.7 and later, used for PDF/A-2, PDF/A-3 and PDF/A-4) and `sRGB-v2-magic.icc` (PDF 1.4, used for PDF/A-1), with the matching grey profiles.

| Item    | Value                                                                                                                                                  |
| ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Source  | [saucecontrol/Compact-ICC-Profiles](https://github.com/saucecontrol/Compact-ICC-Profiles), as vendored by [krilla](https://github.com/LaurenzV/krilla) |
| License | CC0 1.0 Universal (public domain dedication); no attribution required, listed here for provenance                                                      |

The PDF interpreter (`core/assets/icc/`) compiles a compact CMYK profile, `CGATS001Compat-v2-micro.icc` from the same collection, into the native engine. It converts the DeviceCMYK colors of redrawn letterheads to sRGB and is available under CC0 1.0 Universal (`core/assets/icc/LICENSE`).

## EN 16931 code lists

The e-invoice validation checks codes against the code lists for EN 16931 that the European Commission publishes. `scripts/generate-invoice-code-lists.ts` downloads the genericode releases of 15.11.2026 (`digital-genericodes-2026-11-15.zip`) and, for XRechnung, of 15.05.2026 (`digital-genericodes-2026-05-15.zip`), both pinned by their SHA-256, and generates `core/src/invoice/validate/codes/lists.rs` and, with the unit codes for `createInvoice()`, `web/src/invoice/unit-codes.generated.ts`. Only the codes are kept, packed into compact tables: the newer release and what differs in the older one. A few codes are changed so that the lists match those of the CEN validation artefacts, which the validation follows: 1.3.17 and, for XRechnung, 1.3.16 in the pinned KoSIT configuration. B (transferred VAT, for Italy) is added to UNTDID 5305 in both. In the lists for XRechnung, STD replaces STN in ISO 4217, the withdrawn address schemes 0219 and 0220 stay, CII accepts AN in place of SS as a country, and UBL does not accept 18 newer codes of UNTDID 4451 yet. The generator lists each change.

| Item      | Value                                                                                                                                                              |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Source    | [European Commission, eInvoicing code lists](https://ec.europa.eu/digital-building-blocks/sites/download/attachments/467108974/digital-genericodes-2026-05-15.zip) |
| Copyright | © European Union                                                                                                                                                   |
| License   | [Creative Commons Attribution 4.0 International (CC BY 4.0)](https://creativecommons.org/licenses/by/4.0/)                                                         |

## Test fonts (repository only)

The `fixtures/fonts/shaping/` files are renamed subsets for the OpenType shaping comparisons. They retain the source fonts' OpenType layout features and variation axes. Each subset is distributed under the SIL Open Font License 1.1 in its accompanying file.

| Fixture       | Source at Google Fonts revision `97b86ff6`                                                                             | License                   |
| ------------- | ---------------------------------------------------------------------------------------------------------------------- | ------------------------- |
| `Bengali.ttf` | [Noto Sans Bengali](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosansbengali) | `shaping/OFL-Bengali.txt` |
| `Hangul.ttf`  | [Noto Sans KR](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosanskr)           | `shaping/OFL-Hangul.txt`  |
| `Khmer.ttf`   | [Noto Sans Khmer](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosanskhmer)     | `shaping/OFL-Khmer.txt`   |
| `Lao.ttf`     | [Noto Sans Lao](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosanslao)         | `shaping/OFL-Lao.txt`     |
| `Myanmar.ttf` | [Noto Sans Myanmar](https://github.com/google/fonts/tree/97b86ff6f36da243cc5de16185f9e82eebec2970/ofl/notosansmyanmar) | `shaping/OFL-Myanmar.txt` |

The test suites use these repository-only fonts from `fixtures/fonts/`. Sources, the subsetting command and SHA-256 hashes are in `fixtures/fonts/sources.json`, which the test suite verifies. The subsets retain the original font names and the characters the tests use. `web/` holds some of them packed as WOFF2 and WOFF files by `scripts/generate-web-fonts.ts`, under the license of the font. `malformed/` holds inputs the `font` fuzz target derived from them, deliberately broken and kept as regression tests.

| File                                                                                                                                                                                         | Font                                              | Copyright                                    | License file                                             |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------- | -------------------------------------------- | -------------------------------------------------------- |
| `NotoNaskhArabic-Regular.ttf`, `NotoSansHebrew-Regular.ttf`, `NotoSansThai-Regular.ttf`                                                                                                      | Noto Naskh Arabic, Noto Sans Hebrew and Thai      | Copyright 2022 The Noto Project Authors      | `OFL.txt`                                                |
| `NotoSansDevanagari-Subset.ttf`                                                                                                                                                              | Noto Sans Devanagari (subset)                     | Copyright 2022 The Noto Project Authors      | `OFL.txt`                                                |
| `NotoSansSC-Subset.otf`                                                                                                                                                                      | Noto Sans SC (subset)                             | © 2014-2021 Adobe                            | `OFL-NotoSansCJK.txt`                                    |
| `NotoSansCJKjp-Subset.otf`, `NotoSansCJKsc-Subset.otf`                                                                                                                                       | Noto Sans CJK JP and SC (subsets)                 | © 2014-2021 Adobe                            | `OFL-NotoSansCJK.txt`                                    |
| `malformed/fuzz-name-record.otf`                                                                                                                                                             | Noto Sans SC (subset, mutated by the fuzzer)      | © 2014-2021 Adobe                            | `OFL-NotoSansCJK.txt`                                    |
| `NotoColorEmoji-COLRv1-Subset.ttf`, `NotoColorEmoji-CBDT-Subset.ttf`                                                                                                                         | Noto Color Emoji 2.051 (subsets)                  | Copyright 2022 Google Inc.                   | `OFL-NotoColorEmoji.txt`                                 |
| `NotoEmoji-sbix-Subset.ttf`, `NotoEmoji-SVG-Subset.ttf`                                                                                                                                      | Google Color Fonts builds of Noto Emoji (subsets) | Copyright 2013 Google, Inc.                  | `Apache-2.0-color-fonts.txt`, `NOTICE-NotoEmoji-SVG.txt` |
| `OpenSans-Variable-Subset.ttf`                                                                                                                                                               | Open Sans, `wdth` and `wght` axes (subset)        | Copyright 2020 The Open Sans Project Authors | `OFL-OpenSans.txt`                                       |
| The PostScript tests use unchanged font files from fontations' `font-test-data/test_data/ttf/` and `font-test-data/test_data/type1/` at revision `81cd26741b1e12d378849c1c744ec01754cc4ae3`. |

| File                                                                                  | Font                                                                                                               | Copyright                                    | License file                                               |
| ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ | -------------------------------------------- | ---------------------------------------------------------- |
| `fontations/notoserif-regular.subset.pfa`, `fontations/notoserif-regular.subset.pfb`  | Noto Serif Regular 2.007 as Type 1 (subsets)                                                                       | Copyright 2015-2021 Google LLC               | `fontations/OFL.txt`                                       |
| `fontations/noto_serif_display_trimmed.ttf`, `fontations/charstring_path_ops.ttf`     | Noto Serif Display, CFF (subsets)                                                                                  | Copyright 2022 The Noto Project Authors      | `fontations/OFL.txt`                                       |
| `fontations/NotoSansJP-Regular.subset.otf`                                            | Noto Sans CJK JP (subset)                                                                                          | © 2014-2021 Adobe                            | `fontations/OFL.txt`                                       |
| `fontations/material_icons_subset.ttf`, `fontations/material_icons_subset_matrix.ttf` | Google Material Icons (one-glyph subsets)                                                                          | Copyright 2019-2023 Google LLC               | `fontations/Apache-2.0.txt`                                |
| `fontations/cantarell_vf_trimmed.ttf`                                                 | [Cantarell](https://cantarell.gnome.org/) (variable CFF2 subset)                                                   | Copyright 2019 The Cantarell Project Authors | `fontations/OFL-Cantarell.txt`                             |
| `fontations/test_glyphs-glyf_colr_1_variable.ttf`                                     | Fontations' variable COLR test font, adapted from [Google Color Fonts](https://github.com/googlefonts/color-fonts) | Google and Fontations contributors           | `Apache-2.0-color-fonts.txt`, `fontations/LICENSE-MIT.txt` |

`fontations/` holds small fonts from fontations' `font-test-data` (revision `81cd26741b1e12d378849c1c744ec01754cc4ae3`) for the differential tests of the TrueType outline, variation and metrics reader. The files are unchanged copies from `font-test-data/test_data/ttf/` at that revision.

| File                                                                                                                                                                                                                          | Font                                                                        | Copyright                                | License file                                                  |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- | ---------------------------------------- | ------------------------------------------------------------- |
| `fontations/Amstelvar-avar2.A.ttf`                                                                                                                                                                                            | Amstelvar avar2 repro subset (SIL Open Font License 1.1)                    | None stated in the font                  | `fontations/OFL-Amstelvar.txt`                                |
| `fontations/avar2checker.ttf`                                                                                                                                                                                                 | avar2 checker (Apache-2.0)                                                  | None stated in the font                  | `fontations/Apache-2.0.txt`                                   |
| `fontations/cubic_glyf.ttf`, `cvar.ttf`, `glyf_components.ttf`, `gvar_use_my_metrics.ttf`, `hvar_with_truncated_adv_index_map.ttf`, `interpolate_this.ttf`, `mostly_off_curve.ttf`, `simple_glyf.ttf`, `starts_off_curve.ttf` | Fontations test fonts compiled from its own TTX sources (MIT OR Apache-2.0) | Copyright (c) 2019 Fontations Developers | `fontations/LICENSE-MIT.txt`, `fontations/LICENSE-APACHE.txt` |

"Noto" is a trademark of Google LLC.
