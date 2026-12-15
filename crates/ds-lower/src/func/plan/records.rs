//! The planned function records: the PlannedFn row, its declared shape, and the runtime-evidence
//! demand vocabulary the plan keys generic bodies by.

use super::*;

/// The bound extern one callable-value stub answers: the extern's
/// definition, the value site that minted the stub (the shared record's
/// blame span, every later site's refusal riding it), and the solved
/// signature the site's checked fn type carries — the checker records
/// no def type for a bodiless extern declaration, so the mint reads the
/// value use's own type and the record holds it.
#[derive(Clone)]
pub(crate) struct BoundStub {
    /// The bound extern's definition: the bind target and written
    /// signature the one CALL resolves.
    pub(crate) def: DefId,
    /// The value site that minted the stub: the frame's diagnostic
    /// span, and the site the lowering's bound-call validation blames.
    pub(crate) site: Span,
    /// The extern's solved parameter types, in declaration order: the
    /// frame's parameter words, the staged span the CALL marshals.
    pub(crate) params: Rc<[Ty]>,
    /// The extern's solved return: the stub's own return type.
    pub(crate) ret: Ty,
}

/// One planned function: its table name plus the lambda that is its
/// body — a named top-level const's init, or a value-position lambda.
/// The lambda is an owned clone preserving the node's spans, so the
/// checker's span-keyed tables resolve against it unchanged and the
/// walk's borrows never outlive one lowering.
#[derive(Clone)]
pub(crate) struct PlannedFn {
    pub(crate) name: String,
    pub(crate) lambda: Rc<Expr>,
    /// The package definition the function names; `None` for a
    /// synthesized lambda value (no package def exists, and nothing
    /// resolves to it by name — its word calls) and for an impl-member
    /// function (a member declares no package def — its identity is the
    /// mangled table name).
    pub(crate) def: Option<DefId>,
    /// The deinit body's block span when this is a struct's synthesized
    /// deinit function; the checked type recorded there is the unit
    /// return, and the one `self` parameter binds the struct's atom.
    /// `None` for every other planned function.
    pub(crate) deinit: Option<Span>,
    /// The enclosing bindings a synthesized lambda captures, in
    /// first-use order: binder span plus declared type. Always empty
    /// for named functions — a named body resolves its own names.
    pub(crate) captures: Rc<Vec<(Span, Ty)>>,
    /// A declared impl-member body, when this entry is one: the walk
    /// lowers the declaration's params (the `Self` receiver among them)
    /// and block body instead of a lambda's shape. `lambda` still
    /// carries the body block, so its span names the lowering's file.
    pub(crate) decl: Option<Rc<DeclFn>>,
    /// The checker-solved return type, set for declared bodies: a member
    /// function has no def-typed entry the signature path reads.
    pub(crate) ret: Option<Ty>,
    /// The runtime-evidence pairs this frame's body demands, in body
    /// order — a generic body's own sites, every demand lexically
    /// inside its lambdas and spawned subtrees, and every generic
    /// callee's own demands its call sites' records answer in the
    /// runtime form (a lambda's or spawned child's entry carries its own
    /// body's collection when the entry is one). Empty outside generic
    /// bodies.
    pub(crate) evidence: Rc<Vec<RuntimePair>>,
    /// The declared bounds of the generic impl whose member body this
    /// entry lowers (empty elsewhere): a lambda or spawned child
    /// lexically inside the body inherits them, so its own demands
    /// collect at its construction or spawn site.
    pub(crate) bounds: Rc<HashMap<String, HashSet<TraitId>>>,
    /// Whether this entry is a `spawn` expression's child: the
    /// capture block is the entry's own argument area — the spawned
    /// fiber's entry frame writes it exactly where a run entry writes
    /// its parameters, evidence words trailing the captures.
    pub(crate) spawn_child: bool,
    /// Whether this entry is a free generic fn's ONE body: its
    /// declared parameters may sit over the fn's own type variables
    /// (one Raw word each — the runtime kind is the caller's fact), and
    /// every call site entering it stages the body's runtime-evidence
    /// demands as trailing words after the true arguments. False for
    /// impl-member declared bodies, whose parameters stay concrete.
    pub(crate) free_generic: bool,
    /// The instantiation this entry is: one body of a free generic fn,
    /// lowered over the shape an entering site solved. `None` for every
    /// other entry.
    pub(crate) instance: Option<Rc<Instance>>,
    /// The substitution this entry lowers under: its own instantiation's
    /// when it is an instance, the enclosing instance's for a lambda or a
    /// spawned child minted inside one, `None` everywhere else.
    pub(crate) subst: Option<Rc<Subst>>,
    /// The keyed serving copy's receiver relay: the covered union whose
    /// whole staged span the copy's `self` parameter claims, the body
    /// reading the member's claimed words through the union layout's own
    /// offsets. `None` for every other entry.
    pub(crate) relay: Option<Rc<Ty>>,
    /// The per-instance `for comptime` expansion this entry lowers
    /// under: the walked fn's definition and solved arguments. The
    /// instance entry carries its own; a lambda or spawned child minted
    /// inside one inherits it; every other entry is `None`.
    pub(crate) comptime_instance: Option<Rc<ds_check::type_of::InstanceScope>>,
    /// The active `for comptime` copy path at the site that minted this
    /// record, outer-to-inner copy indices: the synthesized body's
    /// per-copy record reads key by it, and a written loop inside the
    /// body pushes its own indices past it. Empty for named bodies.
    pub(crate) comptime_path: Vec<u32>,
    /// The enclosing `for comptime` loops' (loop span, record binder
    /// span) pairs at the minting site, innermost last: a record binder
    /// read inside the synthesized body resolves its loop and copy index
    /// through them, exactly as the enclosing copy's walk does.
    pub(crate) comptime_stack: Vec<(Span, Span)>,
    /// The decoded replayed body this entry lowers, when it is one of a
    /// linked generic fn's (the ONE body or an instance): the lens and
    /// the walk read its bundle where an own-package entry reads the
    /// analyzed tables.
    pub(crate) replay: Option<Rc<ReplayBody>>,
    /// The count of synthesized children (lambdas and spawned children)
    /// minted inside this body so far: the mint ordinal a child's
    /// stable name keys by. The ordinal follows the body's own mint
    /// order, so it replays identically on every plan of the same
    /// source and a child's name never moves with the table.
    pub(crate) next_synthetic: u32,
    /// The bound extern this entry stubs as a callable value: the whole
    /// body is the one bound CALL the entry's own lowering emits — the
    /// plan-time mint a value-used bound extern shares, keyed by the
    /// extern's definition. `None` for every other entry.
    pub(crate) bound_stub: Option<BoundStub>,
}

impl PlannedFn {
    /// The entry skeleton over the two facts every entry carries — its
    /// table name and its body tree — with every optional field at its
    /// neutral default: a push site's struct update spells only the
    /// fields it differs on.
    pub(crate) fn skeleton(name: String, lambda: Rc<Expr>) -> Self {
        Self {
            name,
            lambda,
            def: None,
            deinit: None,
            captures: Rc::new(Vec::new()),
            decl: None,
            ret: None,
            evidence: Rc::new(Vec::new()),
            bounds: Rc::new(HashMap::new()),
            spawn_child: false,
            free_generic: false,
            instance: None,
            subst: None,
            relay: None,
            comptime_instance: None,
            comptime_path: Vec::new(),
            comptime_stack: Vec::new(),
            replay: None,
            next_synthetic: 0,
            bound_stub: None,
        }
    }

    /// Whether call sites entering this body stage its runtime-evidence
    /// demands as trailing words: a free generic fn's body, the ONE form
    /// or an instance alike.
    pub(crate) fn is_generic_body(&self) -> bool {
        self.free_generic || self.instance.is_some()
    }
}

/// One declared body's lowering shape (an impl member's or a free
/// generic fn's): its parameters (binder facts live in the checked
/// tables, keyed by name span) and its body wrapped as the block
/// expression the tail walk lowers.
pub(crate) struct DeclFn {
    pub(crate) params: Rc<Vec<Param>>,
    pub(crate) body: Rc<Expr>,
}

/// One runtime-evidence demand inside a generic body (a generic impl
/// member's or a free generic fn's): the bound type variable a nested
/// trait-method call receives on, plus the member it calls. The body's
/// plan carries the pairs in body order; the call site that enters the
/// body stages one function-table word per pair — the serving member
/// body under its own substitution — and the nested site dispatches
/// through the word at its frame slot.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct RuntimePair {
    /// The declaration's generic parameter name (`t` in `[t: shows]`):
    /// the instance or fn declaration and the body's checking mint their
    /// own variable atoms, so the demand keys by the written name they
    /// share.
    pub(crate) var: String,
    /// The trait member the body calls on it.
    pub(crate) method: MethodId,
}

/// A generic body's runtime-evidence environment: the demand
/// pairs the body's frame stages slots for, plus the declared bounds
/// they collected against — the bounds ride along so a lambda lexically
/// inside the body inherits them and collects its own demands at its
/// construction.
pub(crate) struct EvidenceEnv {
    pub(crate) pairs: Rc<Vec<RuntimePair>>,
    pub(crate) bounds: Rc<HashMap<String, HashSet<TraitId>>>,
}

/// One generic body the package's demand table keys: a free generic fn
/// by its definition, a generic impl's member by the impl item's span
/// and member name, a trait's declared default body by the trait's
/// definition and member name.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum BodyId {
    Free(DefId),
    Member { impl_site: Span, member: String },
    Default { trait_def: DefId, member: String },
}

/// Every generic body's runtime-evidence demands after the package-wide
/// propagation: a body's walk collects its own dot-calls plus, at every
/// call entering another generic body (a free generic fn or a generic
/// inherent member), that callee's own demands whose per-call record
/// answers in the runtime form — keyed onto the calling frame's
/// variables, the same peel the staging's slot lookup runs. A callee's
/// demands may themselves carry callee demands, so the pass iterates
/// until no body's list grows; the walk always reads a callee's list
/// through this table, keyed by the callee's identity.
#[derive(Default, Clone)]
pub(crate) struct Demands {
    pub(in crate::func) pairs: HashMap<BodyId, Rc<Vec<RuntimePair>>>,
}

impl Demands {
    pub(crate) fn insert(&mut self, id: BodyId, pairs: Rc<Vec<RuntimePair>>) {
        self.pairs.insert(id, pairs);
    }

    pub(crate) fn get(&self, id: &BodyId) -> Option<&[RuntimePair]> {
        self.pairs.get(id).map(|pairs| pairs.as_slice())
    }

    /// One body's list as an `Rc` clone (the planning pushes move it
    /// into their `EvidenceEnv`).
    pub(crate) fn rc(&self, id: &BodyId) -> Option<Rc<Vec<RuntimePair>>> {
        self.pairs.get(id).cloned()
    }
}
