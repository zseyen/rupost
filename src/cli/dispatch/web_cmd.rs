//! `rupost web` 子命令派发（本地文件存储、静态资源提供器与 Axum 服务配置）。

use std::path::PathBuf;
use std::sync::Arc;

use rupost::Result;
use rupost::web::{
    AssetProvider, DocumentStore, EmbeddedAssetProvider, LocalDirAssetProvider,
    LocalFsDocumentStore, WebServerConfig, run_web_server,
};

use crate::cli::commands::WebArgs;

pub(super) async fn run_web_cmd(args: WebArgs, default_env: Option<String>) -> Result<()> {
    let store: Arc<dyn DocumentStore> = Arc::new(LocalFsDocumentStore::new(&args.dir));

    let assets: Arc<dyn AssetProvider> = match args.static_dir {
        Some(d) => Arc::new(LocalDirAssetProvider::new(d)),
        None => Arc::new(EmbeddedAssetProvider),
    };

    let config = WebServerConfig {
        store,
        assets,
        readonly: args.readonly,
        working_dir: PathBuf::from(&args.dir),
        default_env,
        allowed_hosts: args.allowed_hosts,
        dev: args.dev,
    };

    run_web_server(config, &args.host, args.port).await
}
