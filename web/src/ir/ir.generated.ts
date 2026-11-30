// Generated from core/crates/rentnerpdf/src/ir.rs by `bun run ir:generate`. Do not edit.

export type Document = { 
/**
 * IR version; must equal [`IR_VERSION`].
 */
v: number, meta?: Meta, pages: Array<Page>, };

export type Meta = { title?: string, author?: string, subject?: string, keywords?: Array<string>, 
/**
 * Natural language of the document as a BCP 47 tag, for example `de-DE`.
 */
lang?: string, };

export type Page = { size?: PageSize, orientation?: Orientation, children?: Array<Node>, };

export type PageSize = NamedPageSize | CustomPageSize;

export type NamedPageSize = "A3" | "A4" | "A5" | "Letter" | "Legal";

export type CustomPageSize = { width: number, height: number, };

export type Orientation = "portrait" | "landscape";

export type Node = { "t": "view" } & ViewNode | { "t": "text" } & TextNode;

export type ViewNode = { children?: Array<Node>, 
/**
 * Structure role for tagged PDF, for example `section` (used from Phase 5).
 */
role?: string, 
/**
 * Language of this subtree as a BCP 47 tag.
 */
lang?: string, };

export type TextNode = { text: string, 
/**
 * Structure role for tagged PDF, for example `h1` or `p` (used from Phase 5).
 */
role?: string, 
/**
 * Language of this text as a BCP 47 tag.
 */
lang?: string, 
/**
 * Replacement text for assistive technology.
 */
alt?: string, };
