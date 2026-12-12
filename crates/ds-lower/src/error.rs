//! Lowering errors: constructs the runtime contract does not yet cover,
//! plus the lowering's own internal-invariant refusals.

use ds_diag::Span;

/// Why a checked package cannot be lowered under the current runtime
/// contract. Every variant names the surface seam that would cover it;
/// none of them is a checker gap — the package checked clean first —
/// except [`LowerError::Internal`], which names a lowering invariant
/// breach (a compiler bug) and asks for a report instead of a seam.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LowerError {
    /// A construct with no runtime contract yet.
    #[error(
        "{what} is outside the M3 runtime contract ({reason}); the checker accepted it, the uop \
         set does not cover it"
    )]
    Unsupported {
        /// Span of the offending node, for diagnostics.
        span: Span,
        /// What the node is.
        what: &'static str,
        /// Which seam the construct needs.
        reason: &'static str,
    },
    /// The lowering's own passes disagreed over a site the checker
    /// accepted clean: the walk and the plan's discovery planned
    /// different bodies, or a record the walk assumed — a solved
    /// dispatch, a parameter record, a use's shape — is missing. A
    /// compiler bug in this crate, never the source's construct, so
    /// the refusal asks for a bug report instead of naming a seam. The
    /// site's span is dropped on purpose: an internal refusal renders
    /// bare, the parser's own internal-error shape, so it never points
    /// at the user's code as if the source were at fault.
    #[error(
        "internal lowering error: {detail} — a lowering invariant breach, not a source problem; \
         report the construct as a bug"
    )]
    Internal {
        /// What disagreed.
        detail: &'static str,
    },
    /// A bound extern's declaration refuses at the C-ABI seam: the
    /// artifact the graph resolves, the symbol the library exports, or
    /// the signature shape the scalar marshaling slice serves.
    #[error("the bound extern `{name}` refuses at the C-ABI seam: {reason}")]
    ForeignBind {
        /// Span of the offending call site.
        span: Span,
        /// The extern's name.
        name: String,
        /// Why the bind refused.
        reason: String,
    },
    /// No lowerable `main` entry: the module needs one.
    #[error("no lowerable `main` entry in the package")]
    NoMain,
    /// The package still carries checker diagnostics.
    #[error("the package carries {count} checker diagnostics; lower only clean packages")]
    NotChecked { count: usize },
    /// The package's affine walk reports violations: the move and deinit
    /// placement lowering derives from that walk's facts hold only over a
    /// clean one, so a moved-then-used value refuses here instead of
    /// lowering code whose deinit could fire twice at runtime.
    #[error(
        "the package carries {count} linear-use violations; lower only linearly clean packages"
    )]
    NotLinear { count: usize },
    /// A function record was rejected by the ds-mod builder.
    #[error("the function record was rejected: {0}")]
    Build(String),
    /// A frame needs more words than the ISA's slot operands address:
    /// the widest frame the uop format's u8 slot operands name. The
    /// budget line decomposes the words the frame's two areas hold.
    #[error(
        "the frame of `{name}` needs {need} slots against the {}-slot cap ({body} body + \
         {staging} staging); split the body into helpers",
        usize::from(ds_abi::uop::MAX_FRAME_SLOTS)
    )]
    FrameTooWide {
        /// The site whose allocation crossed the cap: the expression the
        /// walk was lowering, or the body block when finalization
        /// refuses.
        span: Span,
        /// The function's name.
        name: String,
        /// Words the frame would need.
        need: usize,
        /// Body words the frame holds.
        body: usize,
        /// Outgoing staging (overlay) words beside the body.
        staging: usize,
    },
    /// The served ambient bodies disagree with the plan: the artifact's
    /// function-table prefix is not what planning produced, so the
    /// splice cannot install it. The caller falls back to the fresh
    /// lowering; this is a cache miss, never a source problem.
    #[error("the served ambient bodies disagree with the plan: {detail}")]
    ServedDrift {
        /// What disagreed.
        detail: String,
    },
    /// A linked generic body's records bundle names a producer
    /// declaration this compile's link surface does not bind — or one
    /// two linked declarations both answer: a definition, a method,
    /// a trait, an instance, a module alias. The replay refuses the
    /// body rather than lower a call onto an arbitrary def.
    #[error(
        "the linked generic `{name}`'s body names a producer declaration this compile's link \
         surface does not bind: {refused}"
    )]
    ReplayDeclarationUnbound {
        /// The linked generic fn's own name.
        name: String,
        /// The import declaration whose replay pulled the body in.
        import: Span,
        /// The decode's own refusal, its wording naming the refused kind.
        refused: ds_dsi::RecordsError,
    },
    /// A linked generic body carries a comptime per-instance expansion:
    /// the bundle's instance-keyed rows address the producer's own
    /// instances, which this compile never walks, so the replay refuses
    /// the body instead of lowering an expansion whose facts never
    /// exist here.
    #[error(
        "the linked generic `{name}`'s body carries a comptime per-instance expansion, which a \
         replay cannot re-instantiate"
    )]
    ReplayComptimeExpansion {
        /// The linked generic fn's own name.
        name: String,
        /// The import declaration whose replay pulled the body in.
        import: Span,
    },
    /// A linked generic body's records bundle names an atom — a type,
    /// one of the producer's minted variables — this compile's universe
    /// cannot resolve, so no decoded type could land on a declaration
    /// here.
    #[error(
        "the linked generic `{name}`'s body names a type this compile cannot resolve: {refused}"
    )]
    ReplayAtomUnresolved {
        /// The linked generic fn's own name.
        name: String,
        /// The import declaration whose replay pulled the body in.
        import: Span,
        /// The decode's own refusal, its wording naming the refused name.
        refused: ds_dsi::RecordsError,
    },
    /// A linked module's tag-table row cannot join this compile's own
    /// table: two linked modules disagreeing on one id is a cross-wire
    /// no remap can fix (their code immediates are frozen in their
    /// artifacts), and a row reaching the platform's reserved range has
    /// no id to take.
    #[error("the linked tag row `{name}` (id {id}) cannot join this module's tag table: {reason}")]
    LinkedTagRow {
        /// The row's name.
        name: String,
        /// The row's id.
        id: u8,
        /// Why the row refuses.
        reason: String,
        /// The import declaration whose member served the row.
        import: Span,
    },
}

impl LowerError {
    /// The refusal's registered code when it names a typed door of the
    /// link seam (a replay refusal, a linked tag row) or the lowering's
    /// own internal invariant breach; `None` for every other
    /// package-level condition that renders one line without a code.
    #[must_use]
    pub fn code(&self) -> Option<ds_diag::ErrorCode> {
        match self {
            Self::ReplayDeclarationUnbound { .. } => {
                Some(ds_diag::ErrorCode::ReplayDeclarationUnbound)
            },
            Self::ReplayComptimeExpansion { .. } => {
                Some(ds_diag::ErrorCode::ReplayComptimeExpansion)
            },
            Self::ReplayAtomUnresolved { .. } => Some(ds_diag::ErrorCode::ReplayAtomUnresolved),
            Self::LinkedTagRow { .. } => Some(ds_diag::ErrorCode::LinkedTagRowRefused),
            Self::FrameTooWide { .. } => Some(ds_diag::ErrorCode::FrameSlotsExhausted),
            Self::Internal { .. } => Some(ds_diag::ErrorCode::InternalLowerError),
            _ => None,
        }
    }

    /// The span the diagnostic points at: the offending node's for a
    /// spanned construct, the import declaration a replay or tag-row
    /// refusal answers to; `None` for the package-level errors.
    #[must_use]
    pub fn span(&self) -> Option<Span> {
        match self {
            Self::Unsupported { span, .. }
            | Self::ForeignBind { span, .. }
            | Self::FrameTooWide { span, .. } => Some(*span),
            Self::ReplayDeclarationUnbound { import, .. }
            | Self::ReplayComptimeExpansion { import, .. }
            | Self::ReplayAtomUnresolved { import, .. }
            | Self::LinkedTagRow { import, .. } => Some(*import),
            _ => None,
        }
    }

    /// An [`LowerError::Unsupported`] shorthand.
    pub(crate) fn unsupported(span: Span, what: &'static str, reason: &'static str) -> Self {
        Self::Unsupported { span, what, reason }
    }

    /// A [`LowerError::Internal`] shorthand.
    pub(crate) fn internal(detail: &'static str) -> Self {
        Self::Internal { detail }
    }

    /// Forces a [`Self::Unsupported`]'s span to `span`: a refusal minted
    /// while lowering a generic ONE body names the declaring file's own
    /// text (a stdlib's ambient body), which is no program point the
    /// user wrote — the seeding call site takes the blame, whatever span
    /// the body's own walk minted.
    #[must_use]
    pub(crate) fn blamed_on(self, span: Span) -> Self {
        match self {
            Self::Unsupported {
                span: minted,
                what,
                reason,
            } => {
                let _ = minted;
                Self::unsupported(span, what, reason)
            },
            other => other,
        }
    }

    /// Re-points a sentinel-spanned [`Self::Unsupported`] at the node
    /// whose lowering observed it: shape and word-address refusals are
    /// type-keyed and observe no node, so without this they render
    /// against an unrelated file's first line.
    #[must_use]
    pub(crate) fn respanned(self, span: Span) -> Self {
        match self {
            Self::Unsupported {
                span: sentinel,
                what,
                reason,
            } if sentinel.file.as_u32() == 0 && sentinel.start == 0 && sentinel.end == 0 => {
                Self::unsupported(span, what, reason)
            },
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The internal-invariant refusals answer under their own face: the
    /// dedicated internal code, no span to point at the user's code, and
    /// a render naming the lowering invariant breach and asking for a
    /// bug report.
    #[test]
    fn the_internal_invariant_refusal_answers_under_its_own_face() {
        let err = LowerError::internal("the walk and the discovery disagree over a site");
        assert_eq!(err.code(), Some(ds_diag::ErrorCode::InternalLowerError));
        assert_eq!(err.span(), None);
        let face = err.to_string();
        assert!(face.starts_with("internal lowering error: "), "{face}");
        assert!(face.ends_with("report the construct as a bug"), "{face}");
    }

    /// A genuine construct refusal keeps the runtime-contract face: the
    /// construct's own span and no code, so the two classes never share
    /// one rendered shape.
    #[test]
    fn a_construct_refusal_keeps_the_runtime_contract_face() {
        let span = Span::new(ds_diag::FileId::new(1), 4, 8);
        let err = LowerError::unsupported(span, "a struct payload field", "a seam it needs");
        assert_eq!(err.code(), None);
        assert_eq!(err.span(), Some(span));
        assert!(
            err.to_string()
                .contains("is outside the M3 runtime contract"),
            "{}",
            err
        );
    }
}
