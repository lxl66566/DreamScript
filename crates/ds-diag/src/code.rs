//! Stable `DSnnnn` error-code registry.

use core::{fmt, ops::RangeInclusive};

/// Coarse error class; the thousands digit of a code picks the class.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ErrorClass {
    /// Parse and syntax errors (DS1xxx).
    Parse,
    /// Type-system errors (DS2xxx).
    Type,
    /// Linearity and ownership errors (DS3xxx).
    Linearity,
    /// ABI, bytecode, and module-system errors (DS4xxx).
    Module,
}

impl ErrorClass {
    /// Short lowercase name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Parse => "parse",
            Self::Type => "type",
            Self::Linearity => "linearity",
            Self::Module => "module",
        }
    }

    /// Inclusive numeric range of the class's codes.
    #[must_use]
    pub const fn range(self) -> RangeInclusive<u16> {
        match self {
            Self::Parse => 1000..=1999,
            Self::Type => 2000..=2999,
            Self::Linearity => 3000..=3999,
            Self::Module => 4000..=4999,
        }
    }
}

/// Generates the enum, the string table, the class table, the description
/// table, and `ALL` from one list, so the views cannot drift apart.
macro_rules! error_codes {
    ( $( #[doc = $doc:expr] $variant:ident => $code:literal , $class:ident ),* $(,)? ) => {
        /// Every diagnostic code of the language and toolchain.
        ///
        /// Codes are a stable API once shipped: adding variants is fine,
        /// renumbering is not. The thousands digit picks the error class
        /// (1xxx parse/syntax, 2xxx type system, 3xxx linearity,
        /// 4xxx ABI/bytecode/module). The whole table is pinned by the
        /// `code_table_snapshot` test.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum ErrorCode {
            $( #[doc = $doc] $variant, )*
        }

        impl ErrorCode {
            /// Every registered code, in ascending numeric order.
            pub const ALL: &'static [Self] = &[ $( Self::$variant, )* ];

            /// Stable string form, e.g. `"DS3001"`.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self { $( Self::$variant => $code, )* }
            }

            /// The class the code's thousands digit picks.
            #[must_use]
            pub const fn class(self) -> ErrorClass {
                match self { $( Self::$variant => ErrorClass::$class, )* }
            }

            /// The code's registered description: the variant's own doc
            /// line, the errors reference renders verbatim.
            #[must_use]
            pub const fn doc(self) -> &'static str {
                match self { $( Self::$variant => $doc, )* }
            }
        }

        impl fmt::Display for ErrorCode {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

// Linearity pins at 3xxx (the two-span linear class); the early example
// naming a moved value DS2001 predates the class partition.
error_codes! {
    /// Token not valid at this position.
    UnexpectedToken => "DS1001", Parse,
    /// Input ended while a construct was still open.
    UnexpectedEof => "DS1002", Parse,
    /// Literal does not fit its declared form.
    InvalidLiteral => "DS1003", Parse,
    /// String or raw string left unterminated.
    UnterminatedString => "DS1004", Parse,
    /// Invalid escape sequence in a string literal.
    InvalidEscape => "DS1005", Parse,
    /// Character not valid in any token.
    InvalidChar => "DS1006", Parse,
    /// String interpolation hole malformed: `$` not followed by a name or `{`.
    InvalidInterpolation => "DS1007", Parse,
    /// Bracketing delimiter unclosed, closed by the wrong partner, or stray.
    UnbalancedDelimiter => "DS1008", Parse,
    /// Source nests deeper than the parser's fixed limit.
    NestingTooDeep => "DS1009", Parse,
    /// A trait or impl member is not a `fn` declaration.
    InvalidImplMember => "DS1010", Parse,
    /// One call passes two values for the same named argument.
    DuplicateArgument => "DS1011", Parse,
    /// A default argument value is not a literal.
    NonLiteralDefault => "DS1012", Parse,
    /// A top-level named const-arrow lambda; `fn` is the only named-function declaration.
    NamedConstLambda => "DS1013", Parse,
    /// A top-level statement outside the entry file's script mode.
    TopLevelStatement => "DS1014", Parse,
    /// Script statements synthesize the entry (`main`, the test entry's `$test_main`); the file already declares `main`.
    ScriptMainConflict => "DS1015", Parse,
    /// A match guard's bare identifier directly before `=>` is read as a bare-parameter lambda; parenthesize the guard expression.
    GuardTailLambda => "DS1016", Parse,
    /// A lambda arrow chain deeper than the parser's unbracketed recursion budget.
    ArrowChainTooDeep => "DS1017", Parse,
    /// An `else if` chain deeper than the parser's unbracketed recursion budget.
    ElseChainTooDeep => "DS1018", Parse,
    /// Two comparison operators over one operand list (`a < b < c`); each comparison binds one pair, so parenthesize the grouping or join the separate tests with `&&`.
    ComparisonChain => "DS1019", Parse,
    /// A reserved word appears where the grammar takes no keyword; the message names the word at its own span.
    ReservedWord => "DS1020", Parse,
    /// The parser's own machinery failed: the grammar panicked, or the parse worker could not start or stopped. Never a judgment about the source's syntax.
    InternalParserError => "DS1021", Parse,
    /// An interpolation hole's expression ends at a line break; the hole closes on the line it opens, and only an operator, a control keyword, or a `.` carries the expression over the break.
    InterpolationLineBreak => "DS1022", Parse,

    /// Value's type is not contained in the expected type.
    TypeMismatch => "DS2001", Type,
    /// Inference could not pin a type; there is no `any` fallback.
    InferenceFailed => "DS2002", Type,
    /// Match does not cover the scrutinee type; the message names the missing members as a set.
    NonExhaustiveMatch => "DS2003", Type,
    /// Name not found in scope.
    UnresolvedName => "DS2004", Type,
    /// Two definitions claim one name.
    DuplicateDefinition => "DS2005", Type,
    /// Two trait instance heads intersect; the message names both heads and a witness value type.
    InstanceOverlap => "DS2006", Type,
    /// Wrong number of arguments at a call.
    ArityMismatch => "DS2007", Type,
    /// `?` propagates a member the enclosing return union does not contain.
    PropagationNotContained => "DS2008", Type,
    /// A conditional instance's condition resolution reaches back to itself, directly or transitively.
    ConditionCycle => "DS2009", Type,
    /// Instance lookup found multiple containing heads; the message names the competing heads.
    AmbiguousInstance => "DS2010", Type,
    /// An instance head whose written spellings name checkable atoms but solve to the empty set; a name that is the empty type itself (a zero-case enum) declares a vacuous instance.
    EmptyInstanceHead => "DS2011", Type,
    /// A tuple distribution would mint more atom combinations than the solver's cap.
    TupleDistributionCap => "DS2012", Type,
    /// A trait constraint has no instance for the type; the message names the trait and the type.
    UnsatisfiedConstraint => "DS2013", Type,
    /// Several trait instances match one dot-call; the message names the competing heads.
    AmbiguousCall => "DS2014", Type,
    /// `self` used as a type name; the receiver type is spelled `Self`.
    LowercaseSelfType => "DS2015", Type,
    /// The receiver parameter carries an annotation; spell it `self` or `mut self`.
    AnnotatedReceiver => "DS2016", Type,
    /// `in` right-hand side is not a range; membership is range-only, the list spelling the member call `xs.contains(x)`.
    NonRangeIn => "DS2017", Type,
    /// An impl member's signature disagrees with its trait member's arity, parameter modes, parameter types, or return.
    ImplMemberSignatureMismatch => "DS2018", Type,
    /// An impl member re-declares a parameter default its trait member owns; the trait declaration is the default's single authority.
    ImplMemberDefaultRedeclared => "DS2019", Type,
    /// An impl member declares a parameter default its trait member does not have; there is no trait default to override and the literal never stages at a call site.
    ImplMemberDefaultWithoutTrait => "DS2020", Type,
    /// A trait or impl member's signature declares no receiver; the first parameter is `self` or `mut self`, typed `Self`.
    MemberWithoutReceiver => "DS2021", Type,
    /// A declaration claims the reserved `none` label: a payloaded enum case, a tag of any payload face, or any declaration head (struct, enum, alias, fn, extern fn, trait); `none` is the predeclared unit atom, so the declaration refuses at its own span before the def can claim the name and flip every `none` sentinel in the package.
    ReservedNoneName => "DS2022", Type,
    /// A trait impl provides no body for a trait member that declares no default body; dispatch would have no body to plan.
    ImplMemberWithoutBody => "DS2023", Type,
    /// Reserved (no minting site): a derive family in the vocabulary with no expansion. Every entered family expands today, and a name outside the vocabulary refuses as DS2025.
    DeriveUnimplemented => "DS2024", Type,
    /// A derive name outside the vocabulary; the message names the vocabulary.
    DeriveUnknown => "DS2025", Type,
    /// A derive part refuses structural derivation (a function-typed or ~Copyable part); the message names the part.
    DerivePartRefused => "DS2026", Type,
    /// `==` in a derive list; equality is a universal structural operator and is never derived.
    DeriveEqRefused => "DS2027", Type,
    /// A derive attribute on a declaration that is not a struct, enum, or tag.
    DeriveNonDataItem => "DS2028", Type,
    /// A derive on a declaration carrying its own type parameters; the synthesized member reads its parts through those variables, which the one-body-per-impl runtime seam cannot carry (per-instantiation frames are the JIT tier's).
    DeriveGenericRefused => "DS2029", Type,
    /// A parameter annotated `type` without the `comptime` mode; type values exist only inside comptime evaluation.
    TypeParamNotComptime => "DS2030", Type,
    /// A `comptime` parameter outside the round-one shape: every parameter comptime and `type`-annotated, on a free fn (the message names the broken clause).
    ComptimeParamShape => "DS2031", Type,
    /// A type name used as a value, or a reflection builtin called, outside a comptime evaluation context.
    ComptimeValueOutside => "DS2032", Type,
    /// A world-touching call inside a comptime function: the evaluation's fence refuses it as a compile error.
    ComptimeFenceRefusal => "DS2033", Type,
    /// The comptime evaluator's honest refusals: an argument shape it does not stage, a result it cannot embed, a trap the fenced run raised, or a call reaching a bodiless `fn` signature with no collected body to drive.
    ComptimeEvalRefusal => "DS2034", Type,
    /// A pooled fork-join child's body reaches a sibling-addressing fiber control native.
    PooledControlNative => "DS2035", Type,
    /// A pooled fork-join child's body reaches the world surface.
    PooledWorldCall => "DS2036", Type,
    /// The comptime fence's admission refuses what the evaluation slice cannot plan: a runtime callee with an impure effect row, a generic body's evidence seam, a member call with no planned body, or a deinit-carrying construction the slice plans no hooks for.
    ComptimeCalleeRefusal => "DS2037", Type,
    /// The `#[default]` union-member annotation's refusals: a second annotated member of one union, an annotation no default derivation reads, or one outside an enum case.
    DeriveMemberAnnotation => "DS2038", Type,
    /// A `return` in a value-consumed position: an early exit is a statement, so a block whose value feeds a binding, an argument, or a join arm refuses it.
    ReturnInValuePosition => "DS2039", Type,
    /// A written type application disagrees with its head declaration: a generic applied with the wrong number of type arguments, or a head that takes none (a tag, a case, a value-namespace name, a non-generic declaration).
    TypeApplicationMismatch => "DS2040", Type,
    /// A tag declared with a tuple payload; a tag's payload spells named fields.
    TagPayloadTuple => "DS2041", Type,
    /// A struct field whose type solves to `none` alone; `none` is the optional's absent member, a member of `t?` spellings, never a standalone field type.
    NoneTypedField => "DS2042", Type,
    /// A linked package's exported `const` whose initializer the producer-side evaluation cannot answer: a reach the fence refuses, a trap or runaway the fenced run raised, or an answer outside the const fact's vocabulary.
    LinkedConstEvalRefusal => "DS2043", Type,
    /// A linked package's exported trait member whose declared default body cannot cross the link seam: the body did not plan, demands runtime evidence, or carries an effect row the consumer cannot replay.
    LinkedDefaultBodyRefusal => "DS2044", Type,
    /// A bare tag label matches no member of the expected type: the directed positions (match arms, `is` tests, annotated bindings, parameters, fields, returns) resolve a label against the expected union's members, and no member carries it.
    UnknownTagMember => "DS2045", Type,
    /// A bare tag label matches several members of one expected union: two declarations sharing a label both sit in the expected set, and the qualified spelling `type::label` is the escape hatch. A generic enum head with several applications in one position refuses here too: the constructor names one with the bracket argument beside the case path (`slot::filled[int](7)`) and a match arm with its arm annotation (`slot::filled(v): slot[int]`).
    AmbiguousTagMember => "DS2046", Type,
    /// A linked impl shadows another impl of one trait over one head, or is shadowed: the link resolved the pair by package identity (the root package's own impls over every dependency's, an origin impl over a third party's), and the warning names the winner, the loser, and the action.
    LinkShadowedImpl => "DS2047", Type,
    /// Two linked impls of one trait over one head sit in the same resolution layer (two third parties, or two origins), so no layer of the link identity separates them; the link refuses naming both packages.
    LinkLayerConflict => "DS2048", Type,
    /// A shadowed impl's declaring package statically exercises its own head (its linked artifact baked a statically-resolved instance word naming it), so the link cannot shadow it without one value answering two behaviors; the link refuses naming the loser.
    ShadowedImplExercised => "DS2049", Type,
    /// A call site's `as` selection on a call that dispatches through no trait instance: a free function, an inherent member, a constructor, or an indirect callee has no instance vocabulary to select.
    InstanceSelectionWithoutDispatch => "DS2050", Type,
    /// A call site's `as` selection names no impl of the dispatched trait for the receiver: no impl of the trait carries the name, or the named impl's head does not serve the receiver. The message names the trait, the receiver, and the selection.
    UnknownInstanceSelection => "DS2051", Type,
    /// A root package's inherent impl member shadows a linked member of the same owner type (the root package's own impls over every dependency's, the link layering's root-over-deps rule), and the warning names the winner, the loser, and the action.
    LinkShadowedInherentMember => "DS2052", Type,
    /// A position typed `never` (the empty type): a binding annotation, a parameter, a struct field, or an enum case payload. No value inhabits the type, so the position cannot hold one.
    NeverTypedPosition => "DS2053", Type,
    /// A fn declaration's return type names a type variable no parameter mentions; the variable never solves from a call's arguments, and a diverging declaration answers `never`.
    UnconstrainedReturnVariable => "DS2054", Type,
    /// An impl of a trait carrying the `#[sealed]` origin attribute, from outside the trait's declaring file: the seal admits only the origin's own impls, so a third-party package's impl (a linked trait's consumers included, the root package's own over a dep's sealed trait) and a foreign-file impl of the same package both refuse. The message names the trait and the seal.
    SealedImplRefused => "DS2055", Type,
    /// A write through a checked reference's place: an assignment, a `mut`-receiving member call, or a store through `deref`. `ref[t]` is the read-side grant; mutation runs through the owning container's members, never through the reference.
    ReferencePlaceWritten => "DS2056", Type,
    /// A type whose transitive mention carries a `ref[t]` crossed a fiber boundary: a spawned child's capture, a channel payload, a fork-join answer, or a nursery failure payload. A reference's domain is the arena's owning fiber.
    ReferenceAcrossFiber => "DS2057", Type,
    /// A `ref[t]` on a surface that cannot carry it: a linked package's field, parameter, or return, or an element type that is `~Copyable` or deinit-carrying.
    ReferenceUncarriable => "DS2058", Type,
    /// A declaration whose value layout is cyclic: a struct, tag-payload, or enum case-payload field nests back into its own declaration with no container word between, so no finite frame layout exists. Recursion must be spelled through a container (`box[t]`, `list[t]`, `map[k, v]`, `chan[t]`, `arena[t]`, `ref[t]`).
    CyclicFieldType => "DS2059", Type,
    /// A trait's supertrait graph reaches back to the trait itself, directly or transitively.
    SuperCycle => "DS2060", Type,
    /// The checker's instance machinery failed: a declaration door met a typed error it never renders, or the closure pass over the closed instance set refused a row the declarations had accepted. Never a judgment about the source's construct; the message asks for a bug report.
    InternalCheckError => "DS2061", Type,
    /// A linked package's exported consts read one another in a cycle: no dependency order exists, so no value fact embodies them. The message names the ring.
    LinkedConstCycle => "DS2062", Type,
    /// A derive attribute that names nothing: `#[derive]` bare or `#[derive()]` with an empty list. The attribute's entire effect is absent, so it refuses at the attribute instead of silently dropping.
    DeriveEmptyList => "DS2063", Type,
    /// A `cancel` call the script entry reaches with no nursery frame above it: the call would run on the entry's own fiber and trap at run (a nursery ended by its cancel discipline instead of a clean join). The walk covers the entry's own path — the `main` body plus the same-package plain callees it reaches; a spawned body's cancel answers its own boundary and keeps out.
    CancelOutsideNursery => "DS2064", Type,
    /// A handler, a `map_err`, or a `?` propagation consumed every member of the receiver: the extraction's remainder is the empty set, and no member survives to answer the site. A total spelling (the handler's own result, a fallback argument) keeps the site legal.
    EmptyRemainder => "DS2065", Type,
    /// A match arm's bare identifier spells no case yet reads as one gone wrong: the label nears a case of the tested type in spelling, or it alone swallows one untested payload-less case, and the warning names that case with the spelling that tests it. A deliberate catch-all stays silent when the arm spells `_`, annotates the binder, or uses the bound value.
    NearMissCaseLabel => "DS2066", Type,
    /// A package member reads a top-level `const`/`var` binding's value: only functions and unit tags materialize at package scope, so no runtime value exists to read (the read would refuse at lowering, DS4009). Move the binding into the reading function's body, or pass the value in as a parameter; module-scope value materialization is the const plan's future.
    TopLevelValueUse => "DS2067", Type,
    /// Binding used after being moved.
    MovedThenUsed => "DS3001", Linearity,
    /// Binding read on a path where it may not be initialized yet.
    UninitializedUse => "DS3002", Linearity,
    /// Reserved (no minting site): a copy of a `~Copyable` value. The affine walk reports the second use as DS3001 and a borrowed window escape as DS3005.
    LinearCopy => "DS3003", Linearity,
    /// `deinit` well-formedness broken: not exactly once on all paths.
    DeinitIllFormed => "DS3004", Linearity,
    /// Call-scoped borrow escaped its call.
    BorrowEscapes => "DS3005", Linearity,
    /// A `mut` window parameter receives a `const` binding; spell the binder `var`.
    MutWindowConstReceiver => "DS3006", Linearity,
    /// A for-in body opens a `mut` window over its own iterated binding; the loop's element count froze at entry, so the mutation never joins this loop's walk.
    ForIterMutWindow => "DS3007", Linearity,
    /// A spawned body opens a `mut` window over a binding outliving its nursery block; the refusal is permanent and drive-independent.
    SpawnOutlivedMutWindow => "DS3008", Linearity,
    /// A checked read (`list.get`, `map.get`, `list.first`) whose element carries a deinit claim: the ok side re-spans the element's own words under the miss tag, so the element's hook would fire at the read, and no copy-out or move-out member exists for a claiming element.
    LinearElementRead => "DS3009", Linearity,
    /// A place path rooted at a value that is not copyable is written through: the store mutates the root's words in place, which composes with the root's own deinit claim's seam, so the write cannot lower.
    PlaceRootNotCopyable => "DS3010", Linearity,

    /// Stored source hash does not match the module's source.
    ModuleHashMismatch => "DS4001", Module,
    /// File does not start with the dsmod magic.
    ModuleBadMagic => "DS4002", Module,
    /// dsmod format version not supported.
    ModuleVersionUnsupported => "DS4003", Module,
    /// Bytecode stream failed structural validation.
    BytecodeMalformed => "DS4004", Module,
    /// A cross-package dependency cycle: the resolution front renders the refusal through the diagnostic writer, the cycle's names repeated first and last in the message (`cross-package dependency cycle: a -> b -> a`).
    CrossPackageCycle => "DS4005", Module,
    /// A declared dependency the provider does not serve: the resolution front renders the refusal through the diagnostic writer, the message naming the dep and the demand (for a path dep, the directory and the read's own refusal).
    MissingDependency => "DS4006", Module,
    /// dsmod target-class byte is not a member of the target enum.
    ModuleBadTargetClass => "DS4007", Module,
    /// dsmod section directory broken: unknown kind, duplicate or missing section, or a range outside the file.
    ModuleSectionMalformed => "DS4008", Module,
    /// A checked construct the lowering contract does not cover.
    LowerUnsupported => "DS4009", Module,
    /// A package declares two platform declarations.
    PlatformDuplicate => "DS4010", Module,
    /// A platform declaration names a capability outside the world vocabulary.
    PlatformUnknownCapability => "DS4011", Module,
    /// A definition's world usage needs a capability its platform does not provide.
    PlatformNotProvided => "DS4012", Module,
    /// World-touching code with no platform declaration.
    PlatformMissing => "DS4013", Module,
    /// ds.pkg manifest syntax or structure error: unknown key or section, duplicate key, malformed value, or a non-canonical spelling.
    PackageManifestMalformed => "DS4014", Module,
    /// Reserved (no minting site): a declared dependency minimum above every version the provider offers. The resolution seam renders the refusal as a bare message naming the offered version.
    UnsatisfiableVersionBound => "DS4015", Module,
    /// Reserved (no minting site): a package's content disagreeing with a recorded or pinned blake3 hash. The resolution seam renders the refusal as a bare message naming both identities.
    PackageHashMismatch => "DS4016", Module,
    /// A private definition used from outside its defining file.
    PrivateUse => "DS4017", Module,
    /// An import selects a name its target does not export to dependents.
    ImportNotExported => "DS4018", Module,
    /// An import selects a name no member of the compile unit declares.
    ImportNameMissing => "DS4019", Module,
    /// A visibility modifier on an item that declares no package name, or a `pub import` that re-exports nothing.
    VisNoTarget => "DS4020", Module,
    /// An import selects an exported name whose shape cannot bind across packages: a generic fn, a defaulted parameter, a computed or mutable binding, a type whose layout the surface vocabulary cannot spell (or whose name a local declaration or another linked package owns), or a linked member a module alias serves neither at a call site nor in value position (a function value, a type name).
    ImportUnsupportedShape => "DS4021", Module,
    /// Two imports of one file bind the same name.
    ImportDuplicate => "DS4022", Module,
    /// A file's `##` block index exceeds the checker's DefId block-key field (32 bits); the block is skipped.
    DefIdBlockOverflow => "DS4023", Module,
    /// An import's condition spells nothing the target vocabulary evaluates: a condition names the `os` or `arch` key against one lowercase target-triple word.
    ImportConditionMalformed => "DS4024", Module,
    /// A linked generic body's records bundle names a producer declaration this compile's link surface does not bind (or one two linked declarations both answer): a definition, a method, a trait, an instance, or a module alias. The message names the linked generic and the refused name.
    ReplayDeclarationUnbound => "DS4025", Module,
    /// A linked generic body carries a comptime per-instance expansion: the bundle's instance-keyed rows address the producer's own instances, which this compile never walks, so the replay refuses the body instead of lowering an expansion whose facts never exist here.
    ReplayComptimeExpansion => "DS4026", Module,
    /// A linked generic body's records bundle names an atom — a type, one of the producer's minted variables — this compile's universe cannot resolve. The message names the linked generic and the refused name.
    ReplayAtomUnresolved => "DS4027", Module,
    /// An import selects a linked definition whose mint never completes: a selected type whose structural fact names a word this compile's universe cannot resolve, or a selected fn whose signature names such a type — the def binds no shape, so the selection refuses at its own import row.
    ImportMintRefused => "DS4028", Module,
    /// A linked module's tag-table row cannot join this compile's own table: two linked modules disagreeing on one id (their code immediates frozen in their artifacts), or a row reaching the platform's reserved range. The message names the row and the import that served it.
    LinkedTagRowRefused => "DS4029", Module,
    /// The lowering's own machinery failed: its walk and the plan's discovery disagreed over a site the checker accepted, or a record the walk assumed (a solved dispatch, a parameter record, a use's shape) is missing. Never a judgment about the source's construct; the message asks for a bug report.
    InternalLowerError => "DS4030", Module,
    /// A loaded artifact's target class is not the class the loading tier expects. The file loader takes the tier's expected class and refuses the mismatch naming both classes; the bytes themselves are a valid dsmod file of the other class.
    ModuleTargetClassMismatch => "DS4031", Module,
    /// A function's frame needs more words than the ISA's slot operands address: the 256-slot cap is the widest frame the uop format's u8 slot operands name. The refusal points at the site whose allocation crossed the cap and reports the frame's own budget (body and staging words); split the body into helpers.
    FrameSlotsExhausted => "DS4032", Module,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pins the full registry: every variant's code string and class, in
    /// `ALL` order. Codes are stable API once shipped, so any change to the
    /// table — renumbering, reclassing, reordering, or adding a variant —
    /// must update this snapshot in the same commit, by design.
    #[test]
    fn code_table_snapshot() {
        let snapshot: &[(&str, &str, ErrorClass)] = &[
            ("UnexpectedToken", "DS1001", ErrorClass::Parse),
            ("UnexpectedEof", "DS1002", ErrorClass::Parse),
            ("InvalidLiteral", "DS1003", ErrorClass::Parse),
            ("UnterminatedString", "DS1004", ErrorClass::Parse),
            ("InvalidEscape", "DS1005", ErrorClass::Parse),
            ("InvalidChar", "DS1006", ErrorClass::Parse),
            ("InvalidInterpolation", "DS1007", ErrorClass::Parse),
            ("UnbalancedDelimiter", "DS1008", ErrorClass::Parse),
            ("NestingTooDeep", "DS1009", ErrorClass::Parse),
            ("InvalidImplMember", "DS1010", ErrorClass::Parse),
            ("DuplicateArgument", "DS1011", ErrorClass::Parse),
            ("NonLiteralDefault", "DS1012", ErrorClass::Parse),
            ("NamedConstLambda", "DS1013", ErrorClass::Parse),
            ("TopLevelStatement", "DS1014", ErrorClass::Parse),
            ("ScriptMainConflict", "DS1015", ErrorClass::Parse),
            ("GuardTailLambda", "DS1016", ErrorClass::Parse),
            ("ArrowChainTooDeep", "DS1017", ErrorClass::Parse),
            ("ElseChainTooDeep", "DS1018", ErrorClass::Parse),
            ("ComparisonChain", "DS1019", ErrorClass::Parse),
            ("ReservedWord", "DS1020", ErrorClass::Parse),
            ("InternalParserError", "DS1021", ErrorClass::Parse),
            ("InterpolationLineBreak", "DS1022", ErrorClass::Parse),
            ("TypeMismatch", "DS2001", ErrorClass::Type),
            ("InferenceFailed", "DS2002", ErrorClass::Type),
            ("NonExhaustiveMatch", "DS2003", ErrorClass::Type),
            ("UnresolvedName", "DS2004", ErrorClass::Type),
            ("DuplicateDefinition", "DS2005", ErrorClass::Type),
            ("InstanceOverlap", "DS2006", ErrorClass::Type),
            ("ArityMismatch", "DS2007", ErrorClass::Type),
            ("PropagationNotContained", "DS2008", ErrorClass::Type),
            ("ConditionCycle", "DS2009", ErrorClass::Type),
            ("AmbiguousInstance", "DS2010", ErrorClass::Type),
            ("EmptyInstanceHead", "DS2011", ErrorClass::Type),
            ("TupleDistributionCap", "DS2012", ErrorClass::Type),
            ("UnsatisfiedConstraint", "DS2013", ErrorClass::Type),
            ("AmbiguousCall", "DS2014", ErrorClass::Type),
            ("LowercaseSelfType", "DS2015", ErrorClass::Type),
            ("AnnotatedReceiver", "DS2016", ErrorClass::Type),
            ("NonRangeIn", "DS2017", ErrorClass::Type),
            ("ImplMemberSignatureMismatch", "DS2018", ErrorClass::Type),
            ("ImplMemberDefaultRedeclared", "DS2019", ErrorClass::Type),
            ("ImplMemberDefaultWithoutTrait", "DS2020", ErrorClass::Type),
            ("MemberWithoutReceiver", "DS2021", ErrorClass::Type),
            ("ReservedNoneName", "DS2022", ErrorClass::Type),
            ("ImplMemberWithoutBody", "DS2023", ErrorClass::Type),
            ("DeriveUnimplemented", "DS2024", ErrorClass::Type),
            ("DeriveUnknown", "DS2025", ErrorClass::Type),
            ("DerivePartRefused", "DS2026", ErrorClass::Type),
            ("DeriveEqRefused", "DS2027", ErrorClass::Type),
            ("DeriveNonDataItem", "DS2028", ErrorClass::Type),
            ("DeriveGenericRefused", "DS2029", ErrorClass::Type),
            ("TypeParamNotComptime", "DS2030", ErrorClass::Type),
            ("ComptimeParamShape", "DS2031", ErrorClass::Type),
            ("ComptimeValueOutside", "DS2032", ErrorClass::Type),
            ("ComptimeFenceRefusal", "DS2033", ErrorClass::Type),
            ("ComptimeEvalRefusal", "DS2034", ErrorClass::Type),
            ("PooledControlNative", "DS2035", ErrorClass::Type),
            ("PooledWorldCall", "DS2036", ErrorClass::Type),
            ("ComptimeCalleeRefusal", "DS2037", ErrorClass::Type),
            ("DeriveMemberAnnotation", "DS2038", ErrorClass::Type),
            ("ReturnInValuePosition", "DS2039", ErrorClass::Type),
            ("TypeApplicationMismatch", "DS2040", ErrorClass::Type),
            ("TagPayloadTuple", "DS2041", ErrorClass::Type),
            ("NoneTypedField", "DS2042", ErrorClass::Type),
            ("LinkedConstEvalRefusal", "DS2043", ErrorClass::Type),
            ("LinkedDefaultBodyRefusal", "DS2044", ErrorClass::Type),
            ("UnknownTagMember", "DS2045", ErrorClass::Type),
            ("AmbiguousTagMember", "DS2046", ErrorClass::Type),
            ("LinkShadowedImpl", "DS2047", ErrorClass::Type),
            ("LinkLayerConflict", "DS2048", ErrorClass::Type),
            ("ShadowedImplExercised", "DS2049", ErrorClass::Type),
            (
                "InstanceSelectionWithoutDispatch",
                "DS2050",
                ErrorClass::Type,
            ),
            ("UnknownInstanceSelection", "DS2051", ErrorClass::Type),
            ("LinkShadowedInherentMember", "DS2052", ErrorClass::Type),
            ("NeverTypedPosition", "DS2053", ErrorClass::Type),
            ("UnconstrainedReturnVariable", "DS2054", ErrorClass::Type),
            ("SealedImplRefused", "DS2055", ErrorClass::Type),
            ("ReferencePlaceWritten", "DS2056", ErrorClass::Type),
            ("ReferenceAcrossFiber", "DS2057", ErrorClass::Type),
            ("ReferenceUncarriable", "DS2058", ErrorClass::Type),
            ("CyclicFieldType", "DS2059", ErrorClass::Type),
            ("SuperCycle", "DS2060", ErrorClass::Type),
            ("InternalCheckError", "DS2061", ErrorClass::Type),
            ("LinkedConstCycle", "DS2062", ErrorClass::Type),
            ("DeriveEmptyList", "DS2063", ErrorClass::Type),
            ("CancelOutsideNursery", "DS2064", ErrorClass::Type),
            ("EmptyRemainder", "DS2065", ErrorClass::Type),
            ("NearMissCaseLabel", "DS2066", ErrorClass::Type),
            ("TopLevelValueUse", "DS2067", ErrorClass::Type),
            ("MovedThenUsed", "DS3001", ErrorClass::Linearity),
            ("UninitializedUse", "DS3002", ErrorClass::Linearity),
            ("LinearCopy", "DS3003", ErrorClass::Linearity),
            ("DeinitIllFormed", "DS3004", ErrorClass::Linearity),
            ("BorrowEscapes", "DS3005", ErrorClass::Linearity),
            ("MutWindowConstReceiver", "DS3006", ErrorClass::Linearity),
            ("ForIterMutWindow", "DS3007", ErrorClass::Linearity),
            ("SpawnOutlivedMutWindow", "DS3008", ErrorClass::Linearity),
            ("LinearElementRead", "DS3009", ErrorClass::Linearity),
            ("PlaceRootNotCopyable", "DS3010", ErrorClass::Linearity),
            ("ModuleHashMismatch", "DS4001", ErrorClass::Module),
            ("ModuleBadMagic", "DS4002", ErrorClass::Module),
            ("ModuleVersionUnsupported", "DS4003", ErrorClass::Module),
            ("BytecodeMalformed", "DS4004", ErrorClass::Module),
            ("CrossPackageCycle", "DS4005", ErrorClass::Module),
            ("MissingDependency", "DS4006", ErrorClass::Module),
            ("ModuleBadTargetClass", "DS4007", ErrorClass::Module),
            ("ModuleSectionMalformed", "DS4008", ErrorClass::Module),
            ("LowerUnsupported", "DS4009", ErrorClass::Module),
            ("PlatformDuplicate", "DS4010", ErrorClass::Module),
            ("PlatformUnknownCapability", "DS4011", ErrorClass::Module),
            ("PlatformNotProvided", "DS4012", ErrorClass::Module),
            ("PlatformMissing", "DS4013", ErrorClass::Module),
            ("PackageManifestMalformed", "DS4014", ErrorClass::Module),
            ("UnsatisfiableVersionBound", "DS4015", ErrorClass::Module),
            ("PackageHashMismatch", "DS4016", ErrorClass::Module),
            ("PrivateUse", "DS4017", ErrorClass::Module),
            ("ImportNotExported", "DS4018", ErrorClass::Module),
            ("ImportNameMissing", "DS4019", ErrorClass::Module),
            ("VisNoTarget", "DS4020", ErrorClass::Module),
            ("ImportUnsupportedShape", "DS4021", ErrorClass::Module),
            ("ImportDuplicate", "DS4022", ErrorClass::Module),
            ("DefIdBlockOverflow", "DS4023", ErrorClass::Module),
            ("ImportConditionMalformed", "DS4024", ErrorClass::Module),
            ("ReplayDeclarationUnbound", "DS4025", ErrorClass::Module),
            ("ReplayComptimeExpansion", "DS4026", ErrorClass::Module),
            ("ReplayAtomUnresolved", "DS4027", ErrorClass::Module),
            ("ImportMintRefused", "DS4028", ErrorClass::Module),
            ("LinkedTagRowRefused", "DS4029", ErrorClass::Module),
            ("InternalLowerError", "DS4030", ErrorClass::Module),
            ("ModuleTargetClassMismatch", "DS4031", ErrorClass::Module),
            ("FrameSlotsExhausted", "DS4032", ErrorClass::Module),
        ];
        assert_eq!(
            ErrorCode::ALL.len(),
            snapshot.len(),
            "the code table changed; update this snapshot in the same commit"
        );
        for (&code, &(name, code_str, class)) in ErrorCode::ALL.iter().zip(snapshot) {
            assert_eq!(format!("{code:?}"), name, "variant name at this slot");
            assert_eq!(code.as_str(), code_str, "code string of {name}");
            assert_eq!(code.class(), class, "class of {name}");
        }
    }

    /// Machine checks the snapshot cannot express alone: every code string is
    /// a well-formed `DSnnnn`, its number sits inside its class's thousands
    /// range, strings are unique, `ALL` is strictly ascending, and the table
    /// is terminal at DS4032.
    #[test]
    fn all_codes_well_formed_in_range_unique_and_ascending() {
        let mut prev = 0;
        let mut seen: Vec<&str> = Vec::new();
        for &code in ErrorCode::ALL {
            let s = code.as_str();
            assert!(
                s.starts_with("DS") && s.len() == 6,
                "malformed code string {s}"
            );
            let n: u16 = s[2..].parse().expect("four trailing digits");
            assert!(
                code.class().range().contains(&n),
                "{code} ({n}) outside its class range"
            );
            assert!(!seen.contains(&s), "{s} is registered twice");
            seen.push(s);
            assert!(n > prev, "{code} ({n}) breaks ascending order after {prev}");
            prev = n;
        }
        assert_eq!(prev, 4032, "the table's highest code is DS4032");
    }
}
