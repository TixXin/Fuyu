/// 在同一版里加方法。标为 optional 的方法让旧的测试替身继续可用，调用时回 unsupported。
#[macro_export]
macro_rules! compatible_service {
    (
        $(#[$doc:meta])* pub trait $api:ident as $contract:ident = $name:literal {
            calls { $($(#[$a:meta])* async fn $call:ident($req:ty) -> $ans:ty $(, within $sec:literal)? $(=> $opt:ident)?;)* }
            streams { $($(#[$b:meta])* stream fn $flow:ident($ask:ty) -> $part:ty $(, within $limit:literal)? $(=> $extra:ident)?;)* }
            $($(#[$c:meta])* $kind:ident $signal:ident -> $value:ty;)*
        }
    ) => {
        $(#[$doc])*
        pub trait $api: fuyu_api::Shared + 'static {
            $($crate::compatible_service!(@method [$(#[$a])*] $call [$req] [$ans] [] $($opt)?);)*
            $($crate::compatible_service!(@method [$(#[$b])*] $flow [$ask] [()] [, _out: fuyu_api::Out<$part>] $($extra)?);)*
        }

        $(#[$doc])*
        pub struct $contract;

        const _: () = {
            use fuyu_api::Contract as _;
            use std::sync::Arc;
            fuyu_api::service! {
                trait Transport as Protocol = $name {
                    $(async fn $call($req) -> $ans $(, within $sec)?;)*
                    $(stream fn $flow($ask) -> $part $(, within $limit)?;)*
                    $($kind $signal -> $value;)*
                }
            }

            impl $contract {
                $($(#[$c])* pub const fn $signal() -> fuyu_api::Signal<(), $value> {
                    Protocol::$signal()
                })*
            }

            struct Client(Arc<dyn Transport>);
            struct Server(Arc<dyn $api>);

            impl $api for Client {
                $crate::compatible_service!(@forward [$($call($req) -> $ans;)*] [$($flow($ask) -> $part;)*]);
            }

            impl Transport for Server {
                $crate::compatible_service!(@forward [$($call($req) -> $ans;)*] [$($flow($ask) -> $part;)*]);
            }

            impl fuyu_api::Contract for $contract {
                const NAME: &'static str = Protocol::NAME;
                const METHODS: &'static [&'static str] = Protocol::METHODS;
                const STATES: &'static [&'static str] = Protocol::STATES;
                const EVENTS: &'static [&'static str] = Protocol::EVENTS;
                const WITHIN: &'static [(&'static str, u32)] = Protocol::WITHIN;
                type Api = dyn $api;

                fn proxy(wire: Arc<dyn fuyu_api::Wire>) -> Arc<Self::Api> {
                    Arc::new(Client(Protocol::proxy(wire)))
                }

                fn serve(api: Arc<Self::Api>) -> Arc<dyn fuyu_api::Wire> {
                    Protocol::serve(Arc::new(Server(api)))
                }
            }
        };
    };
    (@method [$($doc:tt)*] $method:ident [$input:ty] [$output:ty] [$($out:tt)*]) => {
        $($doc)*
        fn $method(&self, caller: fuyu_api::Caller, request: $input $($out)*)
            -> fuyu_api::BoxFuture<'_, Result<$output, fuyu_api::Failure>>;
    };
    (@method [$($doc:tt)*] $method:ident [$input:ty] [$output:ty] [$($out:tt)*] optional) => {
        $($doc)*
        fn $method(&self, _caller: fuyu_api::Caller, _request: $input $($out)*)
            -> fuyu_api::BoxFuture<'_, Result<$output, fuyu_api::Failure>> {
            Box::pin(async { Err(fuyu_api::Failure::new("unsupported", stringify!($method))) })
        }
    };
    (@forward [$($call:ident($req:ty) -> $ans:ty;)*] [$($flow:ident($ask:ty) -> $part:ty;)*]) => {
        $(fn $call(&self, caller: fuyu_api::Caller, request: $req)
            -> fuyu_api::BoxFuture<'_, Result<$ans, fuyu_api::Failure>> {
            self.0.$call(caller, request)
        })*
        $(fn $flow(&self, caller: fuyu_api::Caller, request: $ask, out: fuyu_api::Out<$part>)
            -> fuyu_api::BoxFuture<'_, Result<(), fuyu_api::Failure>> {
            self.0.$flow(caller, request, out)
        })*
    };
}
