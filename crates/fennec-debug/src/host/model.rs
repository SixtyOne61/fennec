//! The locals of a frame through DbgEng's data model, the engine behind
//! `dx`: unlike the legacy symbol groups it applies natvis (the `.natvis`
//! files loaded with `.nvload`, and those embedded in PDBs).
//!
//! A frame's locals are `@$curframe.LocalVariables` (parameters, `this`
//! and locals), evaluated once the frame is the engine's scope. Each value
//! is a model object:
//!
//! - an object of the program (a struct, an array): with natvis, its
//!   children are the natvis items (keys of the object, and the iterated
//!   items of `ArrayItems`, `IndexListItems`, `LinkedListItems`…) plus a
//!   `[Raw View]` child holding its fields; without, its fields and base
//!   classes;
//! - a pointer: its address, the natvis display of what it points to, and
//!   the children of the pointee (so `UObject*` shows like `UObject`);
//! - a synthetic object (natvis items, the locals themselves): its keys and
//!   items;
//! - an error: a value that cannot be read, named for what it is
//!   ([`Unavailable`]).
//!
//! Children are read on demand and by pages: iterated items are pulled
//! from the object's iterator only as far as the page asked for.

// The data model's kinds are `windows` constants, matched as patterns.
#![allow(non_upper_case_globals)]

use crate::values::{Unavailable, cut};
use windows::Win32::System::Diagnostics::Debug::Extensions::*;
use windows::core::{BSTR, Interface, PCWSTR};

/// Name of the child that shows an object's fields when natvis replaced
/// them.
pub const RAW_VIEW: &str = "[Raw View]";

/// Fields read for the summary of a struct without a natvis display.
const SUMMARY_FIELDS: usize = 4;

pub struct Model {
    host: IDebugHost,
    evaluator: IDebugHostEvaluator2,
    memory: Option<IDebugHostMemory>,
    _manager: IDataModelManager,
}

impl Model {
    pub fn new(client: &IDebugClient5) -> Result<Model, String> {
        let access: IHostDataModelAccess = client
            .cast()
            .map_err(|e| format!("no data model in this dbgeng.dll: {e}"))?;
        let mut manager = None;
        let mut host = None;
        unsafe { access.GetDataModel(&mut manager, &mut host) }
            .map_err(|e| format!("data model: {e}"))?;
        let (Some(manager), Some(host)) = (manager, host) else {
            return Err("data model: nothing returned".into());
        };
        let evaluator: IDebugHostEvaluator2 = host.cast().map_err(|e| format!("evaluator: {e}"))?;
        let memory = host.cast().ok();
        Ok(Model {
            host,
            evaluator,
            memory,
            _manager: manager,
        })
    }

    fn evaluate(&self, expression: &str) -> Result<IModelObject, String> {
        let context = unsafe { self.host.GetCurrentContext() }.map_err(|e| e.message())?;
        let text = super::engine::wide(expression);
        let mut result = None;
        unsafe {
            self.evaluator.EvaluateExtendedExpression(
                &context,
                PCWSTR(text.as_ptr()),
                None::<&IModelObject>,
                &mut result,
                None,
            )
        }
        .map_err(|e| e.message())?;
        result.ok_or_else(|| "no value".into())
    }

    /// The locals of the engine's current scope frame.
    pub fn locals(&self) -> Result<Node, String> {
        let object = self
            .evaluate("@$curframe.LocalVariables")
            .map_err(|e| format!("locals: {e}"))?;
        Ok(Node::new(object, false))
    }

    /// Whether the first byte of `object` can be read.
    fn readable(&self, object: &IModelObject) -> bool {
        let (Some(memory), Ok(context), Ok(location)) =
            (&self.memory, unsafe { object.GetContext() }, unsafe {
                object.GetLocation()
            })
        else {
            return true;
        };
        let mut byte = 0u8;
        unsafe { memory.ReadBytes(&context, location, (&mut byte as *mut u8).cast(), 1, None) }
            .is_ok()
    }
}

/// A value as the Debug panel shows it.
pub struct Described {
    pub value: String,
    pub type_name: String,
    /// What to list for its children, if it has any.
    pub expand: Option<Node>,
}

/// A child of a node, not read yet.
#[derive(Clone)]
pub struct Child {
    pub name: String,
    object: IModelObject,
    /// The `[Raw View]` of `object`.
    raw: bool,
}

impl Child {
    pub fn describe(&self, model: &Model) -> Described {
        if self.raw {
            return Described {
                value: String::new(),
                type_name: type_name(&self.object),
                expand: Some(Node::new(self.object.clone(), true)),
            };
        }
        describe(model, &self.object)
    }
}

/// An expandable value: its children are listed the first time a page is
/// asked for, iterated items as far as the pages go.
pub struct Node {
    object: IModelObject,
    /// List the fields only (`[Raw View]`).
    raw: bool,
    listed: Option<Vec<Child>>,
    items: Option<IModelIterator>,
    next_item: usize,
}

impl Node {
    fn new(object: IModelObject, raw: bool) -> Node {
        Node {
            object,
            raw,
            listed: None,
            items: None,
            next_item: 0,
        }
    }

    /// Children `[start, start + count)`, and whether more follow.
    pub fn page(&mut self, start: usize, count: usize) -> (Vec<Child>, bool) {
        if self.listed.is_none() {
            let (listed, items) = list(&self.object, self.raw);
            self.listed = Some(listed);
            self.items = items;
        }
        let wanted = start.saturating_add(count).saturating_add(1);
        let listed = self.listed.get_or_insert_with(Vec::new);
        while listed.len() < wanted {
            let Some(items) = &self.items else { break };
            let mut item = None;
            match unsafe { items.GetNext(&mut item, None, None) } {
                Ok(()) => {
                    if let Some(object) = item {
                        listed.push(Child {
                            name: format!("[{}]", self.next_item),
                            object,
                            raw: false,
                        });
                    }
                    self.next_item += 1;
                }
                Err(_) => self.items = None,
            }
        }
        let end = start.saturating_add(count).min(listed.len());
        let page = listed
            .get(start..end)
            .map(<[Child]>::to_vec)
            .unwrap_or_default();
        (page, listed.len() > end)
    }
}

/// The listed children of `object` and the iterator of its items.
fn list(object: &IModelObject, raw: bool) -> (Vec<Child>, Option<IModelIterator>) {
    let target = kind(object) == Some(ObjectTargetObject);
    if raw {
        return (fields(object), None);
    }
    let keys = keys(object);
    let items = iterator(object);
    if target && keys.is_empty() && items.is_none() {
        return (fields(object), None);
    }
    let mut listed = keys;
    if target {
        listed.push(Child {
            name: RAW_VIEW.into(),
            object: object.clone(),
            raw: true,
        });
    }
    (listed, items)
}

fn kind(object: &IModelObject) -> Option<ModelObjectKind> {
    unsafe { object.GetKind() }.ok()
}

/// The keys of `object` that hold values (natvis items, locals), not its
/// methods.
fn keys(object: &IModelObject) -> Vec<Child> {
    let mut found = Vec::new();
    let Ok(keys) = (unsafe { object.EnumerateKeyValues() }) else {
        return found;
    };
    loop {
        let mut name = BSTR::new();
        let mut value = None;
        if unsafe { keys.GetNext(&mut name, Some(&mut value), None) }.is_err() {
            break;
        }
        let Some(value) = value else { continue };
        if kind(&value) == Some(ObjectMethod) {
            continue;
        }
        found.push(Child {
            name: name.to_string(),
            object: value,
            raw: false,
        });
    }
    found
}

/// Base classes then fields of an object of the program. Only those have
/// raw values: asking another kind of object gives no enumerator.
fn fields(object: &IModelObject) -> Vec<Child> {
    let mut found = Vec::new();
    if kind(object) != Some(ObjectTargetObject) {
        return found;
    }
    for symbol in [SymbolBaseClass, SymbolField] {
        let Ok(raw) = (unsafe { object.EnumerateRawValues(symbol, 0) }) else {
            continue;
        };
        loop {
            let mut name = BSTR::new();
            let mut value = None;
            if unsafe { raw.GetNext(Some(&mut name), None, Some(&mut value)) }.is_err() {
                break;
            }
            if let Some(value) = value {
                found.push(Child {
                    name: name.to_string(),
                    object: value,
                    raw: false,
                });
            }
        }
    }
    found
}

/// The iterator of `object`'s items (an array, natvis `ArrayItems`…).
fn iterator(object: &IModelObject) -> Option<IModelIterator> {
    let mut concept = None;
    unsafe {
        object
            .GetConcept(&IIterableConcept::IID, &mut concept, None)
            .ok()?
    };
    let concept: IIterableConcept = concept?.cast().ok()?;
    unsafe { concept.GetIterator(object) }.ok()
}

/// The display string of `object`: a natvis `DisplayString`, a number…
fn display(object: &IModelObject) -> Option<String> {
    let mut concept = None;
    unsafe {
        object
            .GetConcept(&IStringDisplayableConcept::IID, &mut concept, None)
            .ok()?
    };
    let concept: IStringDisplayableConcept = concept?.cast().ok()?;
    unsafe { concept.ToDisplayString(object, None::<&IKeyStore>) }
        .ok()
        .map(|s| s.to_string())
}

fn type_info(object: &IModelObject) -> Option<IDebugHostType> {
    unsafe { object.GetTypeInfo() }.ok()
}

fn type_name(object: &IModelObject) -> String {
    type_info(object)
        .and_then(|t| unsafe { t.GetName() }.ok())
        .map(|n| n.to_string())
        .unwrap_or_default()
}

/// The kind of `ty`, through typedefs.
fn type_kind(ty: &IDebugHostType) -> Option<TypeKind> {
    let kind = unsafe { ty.GetTypeKind() }.ok()?;
    if kind == TypeTypedef
        && let Ok(ty2) = ty.cast::<IDebugHostType2>()
        && let Ok(base) = unsafe { ty2.GetTypedefFinalBaseType() }
    {
        return unsafe { base.GetTypeKind() }.ok();
    }
    Some(kind)
}

/// How the Debug panel shows `object`.
fn describe(model: &Model, object: &IModelObject) -> Described {
    let leaf = |value: String, type_name: String| Described {
        value: cut(&value),
        type_name,
        expand: None,
    };
    match kind(object) {
        Some(ObjectError) => {
            let message = display(object).unwrap_or_default();
            leaf(
                Unavailable::from_message(&message).text().into(),
                String::new(),
            )
        }
        Some(ObjectTargetObjectReference) => match unsafe { object.Dereference() } {
            Ok(target) => describe(model, &target),
            Err(_) => leaf(
                Unavailable::UnreadableMemory.text().into(),
                type_name(object),
            ),
        },
        Some(ObjectIntrinsic) => {
            let ty = type_info(object);
            let name = type_name(object);
            if ty.as_ref().and_then(type_kind) == Some(TypePointer) {
                return describe_pointer(model, object, name);
            }
            leaf(display(object).unwrap_or_default(), name)
        }
        Some(ObjectTargetObject) => {
            let name = type_name(object);
            let value = display(object).unwrap_or_else(|| summary(object));
            let expandable = type_info(object)
                .as_ref()
                .and_then(type_kind)
                .is_some_and(|k| k == TypeUDT || k == TypeArray || k == TypeExtendedArray)
                || unsafe { object.GetNumberOfParentModels() }.unwrap_or(0) > 0;
            Described {
                value: cut(&value),
                type_name: name,
                expand: expandable.then(|| Node::new(object.clone(), false)),
            }
        }
        Some(ObjectSynthetic) => {
            let value = display(object).unwrap_or_default();
            let expandable = !keys(object).is_empty() || iterator(object).is_some();
            Described {
                value: cut(&value),
                type_name: type_name(object),
                expand: expandable.then(|| Node::new(object.clone(), false)),
            }
        }
        _ => leaf(display(object).unwrap_or_default(), type_name(object)),
    }
}

/// A pointer: `0x…` and, when the pointee has a display (natvis, a
/// number), `0x… {display}`; its children are the pointee's.
fn describe_pointer(model: &Model, object: &IModelObject, type_name: String) -> Described {
    let own = display(object);
    let Ok(pointee) = (unsafe { object.Dereference() }) else {
        // `void*`, a function pointer: the address only.
        return Described {
            value: cut(&own.unwrap_or_default()),
            type_name,
            expand: None,
        };
    };
    let address = unsafe { pointee.GetLocation() }.map(|l| l.Offset).ok();
    if address == Some(0) {
        return Described {
            value: "nullptr".into(),
            type_name,
            expand: None,
        };
    }
    let address = address.map_or_else(|| own.clone().unwrap_or_default(), |a| format!("0x{a:x}"));
    if !model.readable(&pointee) {
        // Its children say the same, field by field.
        return Described {
            value: format!("{address} {}", Unavailable::UnreadableMemory.text()),
            type_name,
            expand: describe(model, &pointee).expand,
        };
    }
    let target = describe(model, &pointee);
    let value = match (&own, kind(&pointee)) {
        // The pointer's own display (a `char*` as its text).
        (Some(own), _) if !own.is_empty() && !own.starts_with("0x") => own.clone(),
        (_, Some(ObjectError)) => format!("{address} {}", target.value),
        _ if target.value.is_empty() => address,
        _ => format!("{address} {{{}}}", target.value),
    };
    Described {
        value: cut(&value),
        type_name,
        expand: target.expand,
    }
}

/// `{x=2 y=3}` for a struct without a display: its first fields.
fn summary(object: &IModelObject) -> String {
    let fields = fields(object);
    if fields.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    for field in fields.iter().take(SUMMARY_FIELDS) {
        let value = match kind(&field.object) {
            Some(ObjectIntrinsic) | Some(ObjectTargetObject) => {
                display(&field.object).unwrap_or_else(|| "{…}".into())
            }
            Some(ObjectError) => "?".into(),
            _ => "…".into(),
        };
        parts.push(format!("{}={value}", field.name));
    }
    if fields.len() > SUMMARY_FIELDS {
        parts.push("…".into());
    }
    format!("{{{}}}", parts.join(" "))
}
