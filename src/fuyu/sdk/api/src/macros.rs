/// 声明一个服务：带类型的调用方式，加按「方法名 + JSON」分发的入口。
///
/// ```ignore
/// service! {
///     pub trait Translator as TranslatorV1 = "translator/v1" {
///         async fn translate(Translate) -> Translated, within 120;
///         stream fn rewrite(Rewrite) -> Piece;
///         state engines -> Vec<Engine>;
///         event finished(Job) -> Done;
///     }
/// }
/// ```
///
/// 调用最多等 30 秒。要更久的方法在后面写 `, within <秒数>`，`async fn` 和 `stream fn` 都能写。
/// 提供者没实现的方法默认回 `unsupported`。
/// 大答复可以在方法末尾写 `, split 模块名`。模块用 `send` 发送，用 `join` 合并。
/// 独立的列表项在返回类型后加「, items」，坏一项只跳过这一项。按位置对应的数据不能加。
/// 一条能装下时照常答复。分段时每段都是返回类型，最后答复段数。
#[macro_export]
macro_rules! service {
    ($(#[$meta:meta])* $vis:vis trait $api:ident as $contract:ident = $name:literal { $($body:tt)* }) => {
        $crate::__service!(@sort [$(#[$meta])*] [$vis $api $contract $name] [] [] [] [] $($body)*);
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __named {
    ($name:literal) => {{
        let (_, marked) = concat!("fuyu-use\x01", $name, "\x01").split_at(9);
        marked.split_at($name.len()).0
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __service {
    (@call $wire:expr, $caller:expr, $method:ident, $body:expr, [items]) => {{
        let answer = $wire.call($caller, stringify!($method), $body, $crate::Parts::default()).await?;
        $crate::decode_items(&answer)
    }};
    (@answer $parts:expr, $result:expr, [items]) => {
        $crate::encode(&$result)
    };
    (@call $wire:expr, $caller:expr, $method:ident, $body:expr, []) => {{
        let answer = $wire.call($caller, stringify!($method), $body, $crate::Parts::default()).await?;
        $crate::decode_result(&answer)
    }};
    (@call $wire:expr, $caller:expr, $method:ident, $body:expr, [$codec:ident]) => {
        $crate::Parts::collect_answer($wire.as_ref(), $caller, stringify!($method), $body, $codec::join).await
    };
    (@answer $parts:expr, $result:expr, []) => {
        $crate::encode(&$result)
    };
    (@answer $parts:expr, $result:expr, [$codec:ident]) => {
        $codec::send($parts, $result).await
    };
    (@sort $meta:tt $head:tt [$($calls:tt)*] $flows:tt $states:tt $events:tt $(#[$doc:meta])* async fn $method:ident($request:ty) -> Vec<$item:ty>, items; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head [$($calls)* {[$(#[$doc])*] $method [$request] [Vec<$item>] [] [items]}] $flows $states $events $($rest)*);
    };
    (@sort $meta:tt $head:tt [$($calls:tt)*] $flows:tt $states:tt $events:tt $(#[$doc:meta])* async fn $method:ident($request:ty) -> $answer:ty $(, within $secs:literal)? $(, split $codec:ident)?; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head [$($calls)* {[$(#[$doc])*] $method [$request] [$answer] [$($secs)?] [$($codec)?]}] $flows $states $events $($rest)*);
    };
    (@sort $meta:tt $head:tt $calls:tt [$($flows:tt)*] $states:tt $events:tt $(#[$doc:meta])* stream fn $method:ident($request:ty) -> $part:ty; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head $calls [$($flows)* {[$(#[$doc])*] $method [$request] [$part] []}] $states $events $($rest)*);
    };
    (@sort $meta:tt $head:tt $calls:tt [$($flows:tt)*] $states:tt $events:tt $(#[$doc:meta])* stream fn $method:ident($request:ty) -> $part:ty, within $secs:literal; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head $calls [$($flows)* {[$(#[$doc])*] $method [$request] [$part] [$secs]}] $states $events $($rest)*);
    };
    (@sort $meta:tt $head:tt $calls:tt $flows:tt [$($states:tt)*] $events:tt $(#[$doc:meta])* state $signal:ident -> Vec<$item:ty>, items; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head $calls $flows [$($states)* {[$(#[$doc])*] $signal [()] [Vec<$item>] [decode_items]}] $events $($rest)*);
    };
    (@sort $meta:tt $head:tt $calls:tt $flows:tt [$($states:tt)*] $events:tt $(#[$doc:meta])* state $signal:ident($param:ty) -> $value:ty; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head $calls $flows [$($states)* {[$(#[$doc])*] $signal [$param] [$value] []}] $events $($rest)*);
    };
    (@sort $meta:tt $head:tt $calls:tt $flows:tt [$($states:tt)*] $events:tt $(#[$doc:meta])* state $signal:ident -> $value:ty; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head $calls $flows [$($states)* {[$(#[$doc])*] $signal [()] [$value] []}] $events $($rest)*);
    };
    (@sort $meta:tt $head:tt $calls:tt $flows:tt $states:tt [$($events:tt)*] $(#[$doc:meta])* event $signal:ident($param:ty) -> $value:ty; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head $calls $flows $states [$($events)* {[$(#[$doc])*] $signal [$param] [$value]}] $($rest)*);
    };
    (@sort $meta:tt $head:tt $calls:tt $flows:tt $states:tt [$($events:tt)*] $(#[$doc:meta])* event $signal:ident -> $value:ty; $($rest:tt)*) => {
        $crate::__service!(@sort $meta $head $calls $flows $states [$($events)* {[$(#[$doc])*] $signal [()] [$value]}] $($rest)*);
    };
    (@sort [$($meta:tt)*] [$vis:vis $api:ident $contract:ident $name:literal]
        [$({[$($call_doc:tt)*] $method:ident [$request:ty] [$answer:ty] [$($call_secs:literal)?] [$($codec:ident)?]})*]
        [$({[$($flow_doc:tt)*] $flow:ident [$ask:ty] [$part:ty] [$($flow_secs:literal)?]})*]
        [$({[$($state_doc:tt)*] $state:ident [$state_param:ty] [$state_value:ty] [$($read:ident)?]})*]
        [$({[$($event_doc:tt)*] $event:ident [$event_param:ty] [$event_value:ty]})*]
    ) => {
        $($meta)*
        $vis trait $api: $crate::Shared + 'static {
            $($($call_doc)* fn $method(&self, _caller: $crate::Caller, _request: $request) -> $crate::BoxFuture<'_, Result<$answer, $crate::Failure>> {
                ::std::boxed::Box::pin(async {
                    Err($crate::Failure::new($crate::Failure::UNSUPPORTED, concat!($name, " ", stringify!($method))))
                })
            })*
            $($($flow_doc)* fn $flow(&self, _caller: $crate::Caller, _request: $ask, _out: $crate::Out<$part>) -> $crate::BoxFuture<'_, Result<(), $crate::Failure>> {
                ::std::boxed::Box::pin(async {
                    Err($crate::Failure::new($crate::Failure::UNSUPPORTED, concat!($name, " ", stringify!($flow))))
                })
            })*
        }

        $($meta)*
        $vis struct $contract;

        impl $contract {
            $($($state_doc)* pub const fn $state() -> $crate::Signal<$state_param, $state_value> {
                $crate::Signal::new($crate::__named!($name), stringify!($state), $crate::SignalKind::State)$(.with_reader($crate::$read))?
            })*
            $($($event_doc)* pub const fn $event() -> $crate::Signal<$event_param, $event_value> {
                $crate::Signal::new($crate::__named!($name), stringify!($event), $crate::SignalKind::Event)
            })*
        }

        const _: () = {
            impl $api for $crate::Client<$contract> {
                $(fn $method(&self, caller: $crate::Caller, request: $request) -> $crate::BoxFuture<'_, Result<$answer, $crate::Failure>> {
                    ::std::boxed::Box::pin(async move {
                        let body = $crate::encode_request(&request)?;
                        $crate::__service!(@call self.transport(), caller, $method, body, [$($codec)?])
                    })
                })*
                $(fn $flow(&self, caller: $crate::Caller, request: $ask, out: $crate::Out<$part>) -> $crate::BoxFuture<'_, Result<(), $crate::Failure>> {
                    ::std::boxed::Box::pin(async move {
                        let body = $crate::encode_request(&request)?;
                        let answer = self.transport().call(caller, stringify!($flow), body, out.into_parts()).await?;
                        $crate::decode_result(&answer)
                    })
                })*
            }

            #[allow(dead_code)]
            struct Server(::std::sync::Arc<dyn $api>);

            impl $crate::Wire for Server {
                fn call<'a>(&'a self, caller: $crate::Caller, method: &'a str, body: ::std::vec::Vec<u8>, parts: $crate::Parts) -> $crate::BoxFuture<'a, Result<::std::vec::Vec<u8>, $crate::Failure>> {
                    ::std::boxed::Box::pin(async move {
                        let _ = (&caller, &body, &parts);
                        match method {
                            $(stringify!($method) => $crate::__service!(@answer parts, self.0.$method(caller, $crate::decode::<$request>(&body)?).await?, [$($codec)?]),)*
                            $(stringify!($flow) => {
                                self.0.$flow(caller, $crate::decode::<$ask>(&body)?, $crate::Out::new(parts)).await?;
                                $crate::encode(&())
                            })*
                            other => Err($crate::Failure::new($crate::Failure::NO_METHOD, ::std::format!("{} has no method {other}", $name))),
                        }
                    })
                }
            }

            impl $crate::Contract for $contract {
                const NAME: &'static str = $crate::__named!($name);
                const METHODS: &'static [&'static str] = &[$(stringify!($method),)* $(stringify!($flow),)*];
                const STATES: &'static [&'static str] = &[$(stringify!($state),)*];
                const EVENTS: &'static [&'static str] = &[$(stringify!($event),)*];
                const WITHIN: &'static [(&'static str, u32)] = &[$($((stringify!($method), $call_secs),)?)* $($((stringify!($flow), $flow_secs),)?)*];
                type Api = dyn $api;

                fn proxy(wire: ::std::sync::Arc<dyn $crate::Wire>) -> ::std::sync::Arc<dyn $api> {
                    ::std::sync::Arc::new($crate::Client::<Self>::new(wire))
                }

                fn serve(api: ::std::sync::Arc<dyn $api>) -> ::std::sync::Arc<dyn $crate::Wire> {
                    ::std::sync::Arc::new(Server(api))
                }
            }
        };
    };
}
