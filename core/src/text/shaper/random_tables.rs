//! Builds random but valid OpenType tables for shaping, in every format.

const LOOKUPS: usize = 7;
/// The lookup that attaches marks to letters; the next one attaches marks to marks.
const ATTACHMENTS: usize = LOOKUPS - 2;
const JOINS: usize = ATTACHMENTS - 1;
const DELTA_ROWS: usize = 4;
const REGIONS: usize = 3;
const MARK_SETS: usize = 3;

pub(super) struct Random(pub(super) u64);

impl Random {
    pub(super) fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }

    pub(super) fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }

    pub(super) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    fn within(&mut self, limit: i16) -> u16 {
        let span = 2 * limit as usize + 1;
        (self.below(span) as i16 - limit) as u16
    }
}

/// A table whose offsets lead to the tables written behind it.
#[derive(Default)]
pub(super) struct Table {
    data: Vec<u8>,
    links: Vec<(usize, usize, Vec<u8>)>,
}

impl Table {
    pub(super) fn new(values: &[u16]) -> Self {
        let mut table = Self::default();
        table.extend(values);
        table
    }

    pub(super) fn extend(&mut self, values: &[u16]) {
        self.data
            .extend(values.iter().flat_map(|value| value.to_be_bytes()));
    }

    pub(super) fn link(&mut self, child: Vec<u8>) {
        self.links.push((self.data.len(), 2, child));
        self.extend(&[0]);
    }

    fn link32(&mut self, child: Vec<u8>) {
        self.links.push((self.data.len(), 4, child));
        self.extend(&[0, 0]);
    }

    pub(super) fn finish(mut self) -> Vec<u8> {
        for (at, size, child) in self.links {
            let offset = (self.data.len() as u32).to_be_bytes();
            self.data[at..at + size].copy_from_slice(&offset[4 - size..]);
            self.data.extend(child);
        }
        assert!(self.data.len() < 1 << 16, "offsets have 16 bits");
        self.data
    }
}

pub(super) struct Generator {
    pub(super) random: Random,
    /// The glyphs the lookups are about, some of which only substitutions produce.
    glyphs: Vec<u16>,
    pub(super) marks: Vec<u16>,
}

impl Generator {
    pub(super) fn new(random: Random, glyphs: Vec<u16>) -> Self {
        Self {
            random,
            glyphs,
            marks: Vec::new(),
        }
    }

    fn glyph(&mut self) -> u16 {
        if !self.marks.is_empty() && self.random.one_in(4) {
            self.random.pick(&self.marks)
        } else {
            self.random.pick(&self.glyphs)
        }
    }

    /// A glyph to replace `glyphs`: mostly marks become marks, and others do not.
    fn replacement(&mut self, glyphs: &[u16]) -> u16 {
        if self.random.one_in(6) {
            self.glyph()
        } else if glyphs.iter().all(|glyph| self.marks.contains(glyph)) {
            self.random.pick(&self.marks)
        } else {
            self.random.pick(&self.glyphs)
        }
    }

    /// The glyphs a table is for: more than half of them all.
    fn covered(&mut self) -> Vec<u16> {
        let mut glyphs: Vec<_> = (0..self.glyphs.len()).map(|_| self.glyph()).collect();
        glyphs.sort_unstable();
        glyphs.dedup();
        glyphs
    }

    fn letters(&mut self) -> Vec<u16> {
        let mut glyphs = self.covered();
        glyphs.retain(|glyph| !self.marks.contains(glyph));
        glyphs
    }

    fn coverage(&mut self, glyphs: &[u16]) -> Vec<u8> {
        if self.random.one_in(2) {
            let mut table = Table::new(&[1, glyphs.len() as u16]);
            table.extend(glyphs);
            return table.finish();
        }
        let runs: Vec<_> = glyphs.chunk_by(|a, b| a + 1 == *b).collect();
        let mut table = Table::new(&[2, runs.len() as u16]);
        let mut index = 0;
        for run in runs {
            table.extend(&[run[0], run[run.len() - 1], index]);
            index += run.len() as u16;
        }
        table.finish()
    }

    /// A coverage table for random glyphs.
    fn any_coverage(&mut self) -> Vec<u8> {
        let glyphs = self.covered();
        self.coverage(&glyphs)
    }

    fn classes(&mut self, count: usize) -> Vec<u8> {
        let classes = self.covered().into_iter();
        let classes: Vec<_> = classes
            .map(|glyph| (glyph, self.random.below(count) as u16))
            .collect();
        self.class_definition(&classes)
    }

    /// The classes of `GDEF`: marks are mostly marks, and others are rarely.
    fn glyph_classes(&mut self) -> Vec<u8> {
        let mut glyphs = self.covered();
        glyphs.extend(&self.marks);
        glyphs.sort_unstable();
        glyphs.dedup();
        let classes: Vec<_> = glyphs
            .into_iter()
            .map(|glyph| {
                let mark = self.marks.contains(&glyph) != self.random.one_in(8);
                let class = if mark { 3 } else { self.random.below(3) };
                (glyph, class as u16)
            })
            .collect();
        self.class_definition(&classes)
    }

    fn class_definition(&mut self, classes: &[(u16, u16)]) -> Vec<u8> {
        if self.random.one_in(2) {
            let (first, last) = (classes[0].0, classes[classes.len() - 1].0);
            let mut table = Table::new(&[1, first, last - first + 1]);
            for glyph in first..=last {
                let class = classes.iter().find(|(other, _)| *other == glyph);
                table.extend(&[class.map_or(0, |(_, class)| *class)]);
            }
            return table.finish();
        }
        let mut table = Table::new(&[2, classes.len() as u16]);
        for &(glyph, class) in classes {
            table.extend(&[glyph, glyph, class]);
        }
        table.finish()
    }

    /// A `GDEF` table.
    pub(super) fn definitions(&mut self) -> Vec<u8> {
        let minor = self.random.pick(&[0, 2, 3, 3, 3]);
        let mut table = Table::new(&[1, minor]);
        table.link(self.glyph_classes());
        table.extend(&[0, 0]);
        table.link(self.classes(3));
        if minor >= 2 {
            let mut sets = Table::new(&[1, MARK_SETS as u16]);
            for _ in 0..MARK_SETS {
                sets.link32(self.any_coverage());
            }
            table.link(sets.finish());
        }
        if minor >= 3 {
            table.link32(self.variations());
        }
        table.finish()
    }

    fn variations(&mut self) -> Vec<u8> {
        let mut regions = Table::new(&[2, REGIONS as u16]);
        for axis in 0..REGIONS * 2 {
            // Peaks at the ends of the axes and in between. No region is about
            // the default of both.
            let peaks = [-16384i16, -8192, 8192, 16384, 0];
            let peak = self.random.pick(&peaks[..4 + axis % 2]);
            let (start, end) = match peak {
                0 => (0, 0),
                ..0 => (-16384, 0),
                _ => (0, 16384),
            };
            regions.extend(&[start, peak, end].map(|value: i16| value as u16));
        }
        let mut data = Table::new(&[DELTA_ROWS as u16, 1, REGIONS as u16, 0, 1, 2]);
        for _ in 0..DELTA_ROWS {
            data.extend(&[self.random.within(300)]);
            for _ in 1..REGIONS {
                data.data.push(self.random.below(256) as u8);
            }
        }
        let mut store = Table::new(&[1]);
        store.link32(regions.finish());
        store.extend(&[1]);
        store.link32(data.finish());
        store.finish()
    }

    /// A variation index, or the pixel corrections that only apply to sizes in pixels.
    fn device(&mut self) -> Vec<u8> {
        if self.random.one_in(5) {
            return Table::new(&[12, 13, 1, 0x5000]).finish();
        }
        let row = self.random.below(DELTA_ROWS + 1) as u16;
        Table::new(&[0, row, 0x8000]).finish()
    }

    /// A device table, or none.
    fn link_device(&mut self, table: &mut Table) {
        if self.random.one_in(3) {
            table.extend(&[0]);
        } else {
            table.link(self.device());
        }
    }

    /// A `GPOS` or a `GSUB` table.
    pub(super) fn layout(&mut self, positioning: bool) -> Vec<u8> {
        let tags: &[&[u8; 4]] = if positioning {
            &[b"abvm", b"dist", b"kern", b"mark", b"mkmk", b"test"]
        } else {
            &[
                b"calt", b"ccmp", b"dist", b"liga", b"locl", b"rclt", b"rlig", b"rvrn", b"test",
                b"vert",
            ]
        };
        let varied = self.random.one_in(3);
        let names = [b"DFLT", b"hebr", b"latn"];
        let names = &names[..2 + self.random.below(2)];
        self.layout_for(positioning, tags, names, varied)
    }

    /// A `GSUB` or `GPOS` table with the features `tags` for the scripts
    /// `names`, in sorted order, and with feature variations if `varied`.
    pub(super) fn layout_for(
        &mut self,
        positioning: bool,
        tags: &[&[u8; 4]],
        names: &[&[u8; 4]],
        varied: bool,
    ) -> Vec<u8> {
        let count = tags.len();
        let mut table = Table::new(&[1, u16::from(varied)]);
        let mut scripts = Table::new(&[names.len() as u16]);
        for name in names {
            scripts.data.extend(*name);
            let mut script = Table::default();
            script.link(self.language_system(count));
            script.extend(&[1]);
            script.data.extend(b"DEU ");
            script.link(self.language_system(count));
            scripts.link(script.finish());
        }
        table.link(scripts.finish());
        let mut features = Table::new(&[count as u16]);
        for tag in tags {
            features.data.extend(*tag);
            features.link(self.feature());
        }
        table.link(features.finish());
        let mut lookups = Table::new(&[LOOKUPS as u16]);
        for own in 0..LOOKUPS {
            lookups.link(self.lookup(positioning, own));
        }
        table.link(lookups.finish());
        if varied {
            table.link32(self.feature_variations(count));
        }
        table.finish()
    }

    fn language_system(&mut self, features: usize) -> Vec<u8> {
        let required = if self.random.one_in(3) {
            self.random.below(features) as u16
        } else {
            0xFFFF
        };
        let indices: Vec<_> = (0..features as u16)
            .filter(|_| !self.random.one_in(4))
            .collect();
        let mut table = Table::new(&[0, required, indices.len() as u16]);
        table.extend(&indices);
        table.finish()
    }

    fn feature(&mut self) -> Vec<u8> {
        let lookups: Vec<_> = (0..LOOKUPS as u16)
            .filter(|_| self.random.one_in(3))
            .collect();
        let mut table = Table::new(&[0, lookups.len() as u16]);
        table.extend(&lookups);
        table.finish()
    }

    /// Other lookups for some features in parts of the design space.
    fn feature_variations(&mut self, features: usize) -> Vec<u8> {
        let mut table = Table::new(&[1, 0, 0, 2]);
        for _ in 0..2 {
            let mut conditions = Table::new(&[2]);
            for _ in 0..2 {
                let low = self.random.pick(&[-16384i16, -4096, 0]);
                let high = self.random.pick(&[0i16, 8192, 16384]);
                let axis = self.random.below(2) as u16;
                conditions.link32(Table::new(&[1, axis, low as u16, high as u16]).finish());
            }
            table.link32(conditions.finish());
            let changed: Vec<_> = (0..features as u16)
                .filter(|_| self.random.one_in(2))
                .collect();
            let mut substitution = Table::new(&[1, 0, changed.len() as u16]);
            for index in changed {
                substitution.extend(&[index]);
                substitution.link32(self.feature());
            }
            table.link32(substitution.finish());
        }
        table.finish()
    }

    fn lookup(&mut self, positioning: bool, own: usize) -> Vec<u8> {
        let (kinds, extension): (&[u16], u16) = match (positioning, own) {
            (false, _) => (&[1, 2, 3, 4, 4, 5, 6, 8], 7),
            // One lookup for cursive scripts: a second one would replace its joins.
            (true, JOINS) => (&[1, 2, 3, 3], 9),
            (true, ..ATTACHMENTS) => (&[1, 2, 2, 7, 8], 9),
            (true, ATTACHMENTS..) if self.marks.is_empty() => (&[1, 2], 9),
            // Like in real fonts, the letters have their places before the marks.
            (true, ATTACHMENTS) => (&[4, 5], 9),
            (true, _) => (&[6], 9),
        };
        let kind = self.random.pick(kinds);
        let flags = [0, 0, 0, 0, 2, 4, 8, 0x10, 0x100, 0x200, 1];
        let flags = self.random.pick(&flags);
        let count = if matches!((positioning, kind), (true, 4 | 5)) {
            // HarfRust only looks for the letter of a mark once and keeps it
            // for the next subtable, which may be about another one.
            1
        } else {
            1 + self.random.below(2)
        };
        let extended = self.random.one_in(4);
        let mut table = Table::new(&[if extended { extension } else { kind }, flags, count as u16]);
        for _ in 0..count {
            let subtable = if positioning {
                self.positioning(kind, own)
            } else {
                self.substitution(kind, own)
            };
            if extended {
                let mut wrapper = Table::new(&[1, kind]);
                wrapper.link32(subtable);
                table.link(wrapper.finish());
            } else {
                table.link(subtable);
            }
        }
        if flags & 0x10 != 0 {
            table.extend(&[self.random.below(MARK_SETS) as u16]);
        }
        table.finish()
    }

    fn substitution(&mut self, kind: u16, own: usize) -> Vec<u8> {
        if matches!(kind, 5 | 6) {
            return self.context(false, kind == 6, own);
        }
        let mut glyphs = self.covered();
        let shifted = kind == 1 && self.random.one_in(2);
        if shifted {
            glyphs = self.letters();
        }
        let coverage = self.coverage(&glyphs);
        let mut table = Table::new(&[if kind == 1 && !shifted { 2 } else { 1 }]);
        table.link(coverage);
        if shifted {
            table.extend(&[self.random.within(2)]);
            return table.finish();
        }
        if kind == 8 {
            for _ in 0..2 {
                let count = self.random.below(2);
                table.extend(&[count as u16]);
                for _ in 0..count {
                    table.link(self.any_coverage());
                }
            }
        }
        table.extend(&[glyphs.len() as u16]);
        for glyph in glyphs {
            match kind {
                1 | 8 => table.extend(&[self.replacement(&[glyph])]),
                4 => table.link(self.ligatures(glyph)),
                _ => table.link(self.sequence(glyph, kind == 2)),
            }
        }
        table.finish()
    }

    fn sequence(&mut self, glyph: u16, multiple: bool) -> Vec<u8> {
        let counts: &[usize] = if multiple {
            &[0, 1, 2, 2, 3]
        } else {
            &[0, 1, 2]
        };
        let count = self.random.pick(counts);
        let mut table = Table::new(&[count as u16]);
        for _ in 0..count {
            table.extend(&[self.replacement(&[glyph])]);
        }
        table.finish()
    }

    fn ligatures(&mut self, first: u16) -> Vec<u8> {
        let count = 1 + self.random.below(3);
        let mut table = Table::new(&[count as u16]);
        for _ in 0..count {
            let mut glyphs = vec![first];
            for _ in 0..self.random.pick(&[0, 1, 1, 1, 2]) {
                glyphs.push(self.glyph());
            }
            let mut ligature = Table::new(&[self.replacement(&glyphs), glyphs.len() as u16]);
            ligature.extend(&glyphs[1..]);
            table.link(ligature.finish());
        }
        table.finish()
    }

    /// Lookups for positions of a sequence. Only later lookups: no endless recursion.
    fn actions(&mut self, positioning: bool, input: usize, own: usize) -> Vec<u16> {
        // Another pass of the joins would replace them, see `lookup`.
        let end = if positioning { JOINS } else { LOOKUPS };
        let targets: Vec<_> = (own + 1..end).collect();
        if targets.is_empty() {
            return Vec::new();
        }
        (0..1 + self.random.below(3))
            .flat_map(|_| {
                // Places behind the input exist only if the sequence has grown.
                let at = self.random.below(input + 1);
                [at as u16, self.random.pick(&targets) as u16]
            })
            .collect()
    }

    fn context(&mut self, positioning: bool, chain: bool, own: usize) -> Vec<u8> {
        let format = 1 + self.random.below(3);
        let mut table = Table::new(&[format as u16]);
        if format == 3 {
            self.covered_context(positioning, chain, own, &mut table);
            return table.finish();
        }
        let glyphs = self.covered();
        table.link(self.coverage(&glyphs));
        let by_class = format == 2;
        if by_class {
            for _ in 0..if chain { 3 } else { 1 } {
                table.link(self.classes(3));
            }
        }
        let rows = if by_class { 3 } else { glyphs.len() };
        table.extend(&[rows as u16]);
        for _ in 0..rows {
            if by_class && self.random.one_in(4) {
                table.extend(&[0]);
                continue;
            }
            let mut rules = Table::new(&[2]);
            for _ in 0..2 {
                rules.link(self.rule(positioning, chain, by_class, own));
            }
            table.link(rules.finish());
        }
        table.finish()
    }

    /// The format with a coverage table for each position.
    fn covered_context(&mut self, positioning: bool, chain: bool, own: usize, table: &mut Table) {
        let input = 1 + self.random.below(2);
        let actions = self.actions(positioning, input, own);
        let action_count = actions.len() as u16 / 2;
        if chain {
            for count in [self.random.below(2), input, self.random.below(2)] {
                table.extend(&[count as u16]);
                for _ in 0..count {
                    table.link(self.any_coverage());
                }
            }
            table.extend(&[action_count]);
        } else {
            table.extend(&[input as u16, action_count]);
            for _ in 0..input {
                table.link(self.any_coverage());
            }
        }
        table.extend(&actions);
    }

    fn rule(&mut self, positioning: bool, chain: bool, by_class: bool, own: usize) -> Vec<u8> {
        let input = 1 + self.random.below(2);
        let actions = self.actions(positioning, input, own);
        let action_count = actions.len() as u16 / 2;
        let mut table = Table::default();
        if chain {
            let sides = [self.random.below(2), self.random.below(2)];
            table.extend(&[sides[0] as u16]);
            self.atoms(&mut table, by_class, sides[0]);
            table.extend(&[input as u16]);
            self.atoms(&mut table, by_class, input - 1);
            table.extend(&[sides[1] as u16]);
            self.atoms(&mut table, by_class, sides[1]);
            table.extend(&[action_count]);
        } else {
            table.extend(&[input as u16, action_count]);
            self.atoms(&mut table, by_class, input - 1);
        }
        table.extend(&actions);
        table.finish()
    }

    fn atoms(&mut self, table: &mut Table, by_class: bool, count: usize) {
        for _ in 0..count {
            let atom = if by_class {
                self.random.below(3) as u16
            } else {
                self.glyph()
            };
            table.extend(&[atom]);
        }
    }

    fn value_format(&mut self) -> u16 {
        let format = self.random.pick(&[0, 4, 4, 5, 0xF]);
        if self.random.one_in(3) {
            format | (self.random.below(16) as u16) << 4
        } else {
            format
        }
    }

    fn value(&mut self, format: u16, table: &mut Table) {
        for bit in (0..8).filter(|bit| format & 1 << bit != 0) {
            if bit < 4 {
                table.extend(&[self.random.within(200)]);
            } else {
                self.link_device(table);
            }
        }
    }

    fn anchor(&mut self) -> Vec<u8> {
        let format = 1 + self.random.below(3) as u16;
        let (x, y) = (self.random.within(500), self.random.within(500));
        let mut table = Table::new(&[format, x, y]);
        match format {
            2 => table.extend(&[0]),
            3 => {
                self.link_device(&mut table);
                self.link_device(&mut table);
            }
            _ => {}
        }
        table.finish()
    }

    /// An anchor, or rarely none.
    fn link_anchor(&mut self, table: &mut Table) {
        if self.random.one_in(6) {
            table.extend(&[0]);
        } else {
            table.link(self.anchor());
        }
    }

    fn positioning(&mut self, kind: u16, own: usize) -> Vec<u8> {
        if matches!(kind, 7 | 8) {
            return self.context(true, kind == 8, own);
        }
        let glyphs = match kind {
            1 | 2 => self.covered(),
            // A mark that joins its letter and sits on it would go in circles.
            3 => self.letters(),
            _ => self.marks.clone(),
        };
        let coverage = self.coverage(&glyphs);
        let mut table = Table::default();
        match kind {
            1 => {
                let each = self.random.one_in(2);
                let format = self.value_format();
                table.extend(&[1 + u16::from(each)]);
                table.link(coverage);
                table.extend(&[format]);
                if each {
                    table.extend(&[glyphs.len() as u16]);
                }
                for _ in 0..if each { glyphs.len() } else { 1 } {
                    self.value(format, &mut table);
                }
            }
            2 => self.pairs(&glyphs, coverage, &mut table),
            3 => {
                table.extend(&[1]);
                table.link(coverage);
                table.extend(&[glyphs.len() as u16]);
                for _ in 0..2 * glyphs.len() {
                    self.link_anchor(&mut table);
                }
            }
            _ => self.attachments(kind, glyphs.len(), coverage, &mut table),
        }
        table.finish()
    }

    fn attachments(&mut self, kind: u16, count: usize, coverage: Vec<u8>, table: &mut Table) {
        let classes = 1 + self.random.below(2);
        let bases = if kind == 6 {
            self.marks.clone()
        } else {
            // Not the marks, even if they count as letters: the next lookup
            // could move them, see `resolve_attachments`.
            self.letters()
        };
        table.extend(&[1]);
        table.link(coverage);
        table.link(self.coverage(&bases));
        table.extend(&[classes as u16]);
        let mut marks = Table::new(&[count as u16]);
        for _ in 0..count {
            marks.extend(&[self.random.below(classes) as u16]);
            marks.link(self.anchor());
        }
        table.link(marks.finish());
        let mut rows = Table::new(&[bases.len() as u16]);
        for _ in &bases {
            if kind == 5 {
                let components = self.random.below(4);
                let mut ligature = Table::new(&[components as u16]);
                for _ in 0..components * classes {
                    self.link_anchor(&mut ligature);
                }
                rows.link(ligature.finish());
            } else {
                for _ in 0..classes {
                    self.link_anchor(&mut rows);
                }
            }
        }
        table.link(rows.finish());
    }

    fn pairs(&mut self, glyphs: &[u16], coverage: Vec<u8>, table: &mut Table) {
        // Most fonts only adjust the advance of the first glyph.
        let kerning = self.random.one_in(2);
        let first = if kerning { 4 } else { self.value_format() };
        let second = if kerning { 0 } else { self.value_format() };
        let by_class = self.random.one_in(2);
        table.extend(&[1 + u16::from(by_class)]);
        table.link(coverage);
        table.extend(&[first, second]);
        if by_class {
            table.link(self.classes(3));
            table.link(self.classes(3));
            table.extend(&[3, 3]);
            for _ in 0..9 {
                self.value(first, table);
                self.value(second, table);
            }
            return;
        }
        table.extend(&[glyphs.len() as u16]);
        for _ in glyphs {
            let seconds = self.covered();
            let mut set = Table::new(&[seconds.len() as u16]);
            for glyph in seconds {
                set.extend(&[glyph]);
                self.value(first, &mut set);
                self.value(second, &mut set);
            }
            table.link(set.finish());
        }
    }

    /// A `VORG` table, with an origin of their own for some glyphs.
    pub(super) fn vertical_origins(&mut self) -> Vec<u8> {
        let glyphs = self.covered();
        let mut table = Table::new(&[1, 0, self.random.within(900), glyphs.len() as u16]);
        for glyph in glyphs {
            table.extend(&[glyph, self.random.within(900)]);
        }
        table.finish()
    }

    /// A `VVAR` table for the first `glyphs` glyphs.
    pub(super) fn vertical_variations(&mut self, glyphs: usize) -> Vec<u8> {
        let mut table = Table::new(&[1, 0]);
        table.link32(self.variations());
        // Heights, top and bottom side bearings, and origins.
        for _ in 0..4 {
            if self.random.one_in(4) {
                table.extend(&[0, 0]);
                continue;
            }
            let mut rows = Table::new(&[0x1F, glyphs as u16]);
            for _ in 0..glyphs {
                rows.extend(&[self.random.below(DELTA_ROWS + 1) as u16]);
            }
            table.link32(rows.finish());
        }
        table.finish()
    }

    /// A `gvar` table for glyphs with these numbers of `points`. It only moves
    /// the points behind those of the outlines, which stand for the metrics.
    pub(super) fn metric_variations(&mut self, points: &[u16]) -> Vec<u8> {
        const HEADER: usize = 20;
        let start = HEADER + 4 * (points.len() + 1);
        let mut table = Table::new(&[1, 0, 2, 0, 0, start as u16, points.len() as u16, 1]);
        table.extend(&[0, start as u16]);
        let mut glyphs = Table::default();
        for &count in points {
            table.extend(&[0, glyphs.data.len() as u16]);
            // One set of deltas for each end of the first axis.
            glyphs.extend(&[2, 20]);
            for peak in [-16384i16, 16384] {
                glyphs.extend(&[28, 0xA000, peak as u16, 0]);
            }
            for _ in 0..2 {
                // Four points by their distances in words, then x and y.
                glyphs.data.extend([4, 0x83]);
                glyphs.extend(&[count, 1, 1, 1]);
                for _ in 0..2 {
                    glyphs.data.push(0x43);
                    for _ in 0..4 {
                        glyphs.extend(&[self.random.within(600)]);
                    }
                }
            }
        }
        table.extend(&[0, glyphs.data.len() as u16]);
        table.data.extend(glyphs.finish());
        table.finish()
    }

    /// A `kern` table in the layout of OpenType, or in the one of Apple.
    pub(super) fn kerning(&mut self) -> Vec<u8> {
        let apple = self.random.one_in(2);
        let mut table = if apple {
            Table::new(&[1, 0, 0, 2])
        } else {
            Table::new(&[0, 2])
        };
        for _ in 0..2 {
            let mut pairs: Vec<_> = (0..30).map(|_| (self.glyph(), self.glyph())).collect();
            pairs.sort_unstable();
            pairs.dedup();
            let length = 8 + 6 * pairs.len() as u16;
            if apple {
                table.extend(&[0, length + 8, 0, 0]);
            } else {
                // Vertical values do not apply to horizontal text.
                let coverage = self.random.pick(&[1, 1, 1, 0]);
                table.extend(&[0, length + 6, coverage]);
            }
            table.extend(&[pairs.len() as u16, 0, 0, 0]);
            for (left, right) in pairs {
                table.extend(&[left, right, self.random.within(300)]);
            }
        }
        table.finish()
    }
}
