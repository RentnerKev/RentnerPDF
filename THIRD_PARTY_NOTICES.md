# Third-party notices

RentnerPDF is distributed under the [MIT license](LICENSE). Its engines have no third-party dependencies, but parts of their code are adapted from other projects, and the packages ship fonts and data of others. Their licenses ask for the notices in this file.

`@rentnerkev/pdf` ships this file, the default fonts, the substitute fonts of the PDF viewer and the WebAssembly engines. Each native platform package ships this file and its engine. At the end, the packages list the engines they contain, with the license of the embedded ICC profiles.

Paths below `core/`, `web/` and `scripts/` refer to the [source code](https://github.com/RentnerKev/RentnerPDF). The fonts that only the tests and benchmarks of the repository use are listed in [`fixtures/fonts/`](https://github.com/RentnerKev/RentnerPDF/blob/main/fixtures/fonts/README.md).

## Projects under the MIT License

RentnerPDF contains code or data of these projects. Those that offer a choice of licenses are used under the MIT License.

| Project                                                                                          | Copyright                                                  | Part of RentnerPDF                                                                      |
| ------------------------------------------------------------------------------------------------ | ---------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| [Hayro](https://github.com/LaurenzV/hayro/tree/3f3825c3e50bb41ed6ec6c3f4b6007978bd13def)         | Copyright (c) The Hayro Authors                            | The PDF interpreter in `core/src/interpreter/`, with its CMap parser and image decoders |
| [krilla](https://github.com/LaurenzV/krilla/tree/e750d27eeb5c5f2ce534209fd90b3206c522d39e) 0.8.2 | Copyright (c) 2024 Laurenz Stampfl                         | The PDF output in `core/src/pdf/`                                                       |
| [fontations](https://github.com/googlefonts/fontations)                                          | Copyright (c) 2019 Fontations Developers                   | The font readers in `core/src/fonts/` and the color glyphs in `core/src/pdf/text/colr/` |
| [pdf-writer](https://github.com/typst/pdf-writer) 0.15                                           | The authors of pdf-writer (its license names no holder)    | The interface and parts of the PDF writer in `core/src/pdf/writer/`                     |
| [kurbo](https://github.com/linebender/kurbo) 0.13                                                | Copyright (c) 2018 Raph Levien                             | The interface and parts of the geometry in `core/src/geometry/`                         |
| [rustc-hash](https://github.com/rust-lang/rustc-hash) 2.1.4                                      | Copyright (c) The Rust Project Developers                  | The hash function in `core/src/hash/fx.rs`                                              |
| [Brotli](https://github.com/google/brotli)                                                       | Copyright (c) 2009, 2010, 2013-2016 by the Brotli Authors. | The dictionary and the word transforms for WOFF2 fonts in `core/src/brotli/`            |
| [Tailwind CSS](https://github.com/tailwindlabs/tailwindcss) 4.3.5                                | Copyright (c) Tailwind Labs, Inc.                          | The default theme, unchanged, in `core/assets/theme/tailwind-theme.css`                 |

- **Hayro:** The interpreter comes from `hayro-interpret`, `hayro-syntax` and `hayro-font`, the CMap parser and the image decoders from `hayro-cmap` 0.1.2, `hayro-postscript` 0.2.0, `hayro-ccitt` 0.6.0, `hayro-jbig2` 0.5.0 and `hayro-jpeg2000` 0.6.0. The PDF viewer draws pages with it, and PDF/A and PDF/UA output redraws letterheads with it.
- **fontations:** Reading TrueType, CFF, CFF2 and Type 1 fonts with their outlines, variations, metrics, bitmap, SVG and color glyphs follows `read-fonts` 0.41, `skrifa` 0.44 and `font-types`. The list of fonts that need their instructions comes from `skrifa`.

The MIT License:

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

Four of the [hyphenation patterns](#hyphenation-patterns) are under the same license.

## pdf.js and Apache PDFBox

These parts come from projects under the Apache License 2.0. Hayro ported them to Rust, and RentnerPDF has changed them further.

| Project                                                                                   | Copyright                                                                              | Part of RentnerPDF                                                                                                                                                   |
| ----------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [pdf.js](https://github.com/mozilla/pdf.js/tree/06f44916c8936b92f464d337fe3a0a6b2b78d5b4) | Copyright 2012 Mozilla Foundation                                                      | The conversion of calibrated colors in `core/src/interpreter/color/cal_rgb.rs` and `cal_gray.rs`, and glyph names of TeX fonts in `core/assets/glyphs/glyphlist.txt` |
| [Apache PDFBox](https://github.com/apache/pdfbox)                                         | Copyright 2014 The Apache Software Foundation. Copyright (c) 2002-2007, www.pdfbox.org | The list of dictionary keys in `core/src/interpreter/syntax/object/dict.rs`                                                                                          |

Apache PDFBox includes software developed at The Apache Software Foundation (<http://www.apache.org/>). It is based on source code originally developed in the PDFBox and FontBox projects.

```text
                                 Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS
```

## Ryū

The formatting of numbers in `core/src/pdf/writer/real.rs` adapts the `f32` path of [Ryū](https://github.com/ulfjack/ryu) by Ulf Adams, as ported to Rust in the [`ryu`](https://github.com/dtolnay/ryu) crate 1.0.23 by David Tolnay. Both are distributed under Apache-2.0 OR BSL-1.0. RentnerPDF uses it under the Boost Software License 1.0:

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

## tiny-skia

The matrix calculations in `core/src/geometry/matrix.rs` are adapted from `tiny-skia-path` 0.12 of [tiny-skia](https://github.com/linebender/tiny-skia).

```text
Copyright (c) 2011 Google Inc. All rights reserved.
Copyright (c) 2020 Yevhenii Reizner All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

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

## OpenJPEG

The conversion of CIELab colors in `core/src/interpreter/codec/jpx.rs` comes from [OpenJPEG](https://github.com/uclouvain/openjpeg), and the bit-plane decoder of JPEG 2000 follows ideas from it.

```text
The copyright in this software is being made available under the 2-clauses
BSD License, included below. This software may be subject to other third
party and contributor rights, including patent rights, and no such rights
are granted under this license.

Copyright (c) 2002-2014, Universite catholique de Louvain (UCL), Belgium
Copyright (c) 2002-2014, Professor Benoit Macq
Copyright (c) 2003-2014, Antonin Descampe
Copyright (c) 2003-2009, Francois-Olivier Devaux
Copyright (c) 2005, Herve Drolon, FreeImage Team
Copyright (c) 2002-2003, Yannick Verschueren
Copyright (c) 2001-2003, David Janssens
Copyright (c) 2011-2012, Centre National d'Etudes Spatiales (CNES), France
Copyright (c) 2012, CS Systemes d'Information, France

All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS `AS IS'
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED.  IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.
```

## Adobe Glyph List

The engines embed the names and characters of the [Adobe Glyph List](https://github.com/adobe-type-tools/agl-aglfn) 2.0 and of Adobe's list for ITC Zapf Dingbats. The first is part of `core/assets/glyphs/glyphlist.txt`, the second is in `core/src/interpreter/pdf_font/generated/zapf_dings.rs`.

```text
Copyright 2002-2019 Adobe (http://www.adobe.com/).

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

Redistributions of source code must retain the above copyright notice,
this list of conditions and the following disclaimer.

Redistributions in binary form must reproduce the above copyright
notice, this list of conditions and the following disclaimer in the
documentation and/or other materials provided with the distribution.

Neither the name of Adobe nor the names of its contributors may be
used to endorse or promote products derived from this software without
specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Unicode data and text segmentation

The engines embed tables that are generated from the [Unicode 18.0.0 Character Database](https://www.unicode.org/Public/18.0.0/ucd/) under Unicode License V3.

The rules for graphemes and line breaks are generated from [ICU4X 2.4.0](https://github.com/unicode-org/icu4x/tree/031d9e89f6a3fd26a14491e090729d46094328fd), and the code that applies them is adapted from it. The Thai, Lao, Khmer and Myanmar dictionaries are derived from the [word break data of ICU](https://github.com/unicode-org/icu/tree/release-79.1rc/icu4c/source/data/brkitr/dictionaries).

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

## HarfBuzz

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

## E-invoice XML schemas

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

## EN 16931 code lists

The validation of e-invoices checks codes against the lists for EN 16931 that the European Commission publishes: the releases of 15.11.2026 and, for XRechnung, of 15.05.2026. `scripts/generate-invoice-code-lists.ts` pins both by their SHA-256 and generates `core/src/invoice/validate/codes/lists.rs` and `web/src/invoice/unit-codes.generated.ts`.

The lists are changed: only the codes are kept, in compact tables, and a few codes follow the validation artefacts of CEN 1.3.17 and 1.3.16 instead. The generator names each of these changes.

| Item      | Value                                                                                                                                                                                                                                                                                                              |
| --------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Source    | European Commission, eInvoicing code lists: [15.11.2026](https://ec.europa.eu/digital-building-blocks/sites/download/attachments/467108974/digital-genericodes-2026-11-15.zip), [15.05.2026](https://ec.europa.eu/digital-building-blocks/sites/download/attachments/467108974/digital-genericodes-2026-05-15.zip) |
| Copyright | © European Union                                                                                                                                                                                                                                                                                                   |
| License   | [Creative Commons Attribution 4.0 International (CC BY 4.0)](https://creativecommons.org/licenses/by/4.0/)                                                                                                                                                                                                         |

## Noto Sans

The default font family, shipped as unmodified files in `dist/fonts/` (source: `web/src/fonts/`).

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

| Item      | Value                                                                                                                                                                                        |
| --------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Files     | `FoxitSans*.pfb`, `FoxitSerif*.pfb`, `FoxitFixed*.pfb` (regular, bold, italic, bold italic), `FoxitSymbol.pfb`, `FoxitDingbats.pfb`                                                          |
| Copyright | Copyright 2014 PDFium Authors; original code copyright 2014 Foxit Software Inc.                                                                                                              |
| License   | BSD-style license of PDFium, below; full text in `dist/fonts/LICENSE_FOXIT`                                                                                                                  |
| Source    | [PDFium](https://pdfium.googlesource.com/pdfium/), taken from the copy in [Hayro](https://github.com/LaurenzV/hayro) at commit `3edadef18b22fa36c9e836306beac99282fa1ff7` (hayro-font 0.6.0) |
| Integrity | Download URLs and SHA-256 hashes in `dist/fonts/foxit-sources.json`; the test suite verifies them                                                                                            |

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

## Hyphenation patterns

The engines embed patterns of the [hyph-utf8 project](https://www.hyphenation.org/tex) for five languages. `core/assets/hyphenation/` holds the [unmodified files](https://github.com/typst/hypher/tree/d81cc506416bffef2a75ee2dc969d4b41bc36613/patterns).

| Language                   | Pattern file       | Copyright                                                                    | License                                                                  |
| -------------------------- | ------------------ | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| German (reformed spelling) | `hyph-de-1996.tex` | Copyright (c) 2013-2024 Deutschsprachige Trennmustermannschaft               | [MIT](#projects-under-the-mit-license)                                   |
| English (American)         | `hyph-en-us.tex`   | Copyright (C) 1990, 2004, 2005 Gerard D.C. Kuiken                            | Notice below                                                             |
| Spanish                    | `hyph-es.tex`      | Copyright (C) 1993, 1997 Javier Bezos, 2001-2019 Javier Bezos, CervanTeX     | [MIT](#projects-under-the-mit-license)                                   |
| French                     | `hyph-fr.tex`      | Copyright (C) 1994-2002 Daniel Flipo, Bernard Gaulle, 2016 Arthur Reutenauer | [MIT](#projects-under-the-mit-license)                                   |
| Italian                    | `hyph-it.tex`      | Copyright (C) 2008-2011 Claudio Beccari                                      | [MIT](#projects-under-the-mit-license) (the file offers LPPL 1.3 or MIT) |

The English patterns carry this notice:

```text
Copying and distribution of this file, with or without modification,
are permitted in any medium without royalty provided the copyright
notice and this notice are preserved.
```

The Dutch patterns are not part of the npm packages. The Cargo feature `hyphenation-dutch` embeds `hyph-nl.tex` (Copyright (C) 1996 Piet Tutelaers, [LPPL version 1 or later](https://www.latex-project.org/lppl/)).

## ICC profiles

The engines embed profiles from [Compact ICC Profiles](https://github.com/saucecontrol/Compact-ICC-Profiles) (`core/assets/icc/`): sRGB and grey for the colors and the output intent of PDF/A, and `CGATS001Compat-v2-micro.icc` to convert CMYK colors in the PDF viewer and in redrawn letterheads. They are in the public domain under CC0 1.0 Universal and are listed here for their origin.
