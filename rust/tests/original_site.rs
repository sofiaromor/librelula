use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use std::path::PathBuf;
use tower::ServiceExt;

// Deliberately tiny synthetic build fixture, never served as Librélula itself.
struct Site {
    root: PathBuf,
    build: PathBuf,
    images: PathBuf,
}

impl Site {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/test-sites")
            .join(format!("{}-{nonce}", std::process::id()));
        let build = root.join("build");
        let images = root.join("images");
        std::fs::create_dir_all(build.join("assets")).unwrap();
        std::fs::create_dir_all(&images).unwrap();
        std::fs::write(build.join("index.html"), b"<!doctype html><html><body><div id=\"root\">original-test</div><script src=\"/assets/app.js\"></script></body></html>").unwrap();
        std::fs::write(build.join("assets/app.js"), b"console.log('test-build')").unwrap();
        std::fs::write(images.join("logo.svg"), b"<svg></svg>").unwrap();
        Self {
            root,
            build,
            images,
        }
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[tokio::test]
async fn original_html_and_assets_are_served_without_rewriting_them() {
    let site = Site::new();
    let app = librelula_web::original_site_app(None, &site.build, &site.images).unwrap();
    for (uri, file) in [
        ("/?profile=123&tab=shelf", site.build.join("index.html")),
        ("/assets/app.js", site.build.join("assets/app.js")),
        ("/images/logo.svg", site.images.join("logo.svg")),
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        assert!(
            response.headers().get("content-security-policy").is_none(),
            "The demo's script ban must not break the original frontend"
        );
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(bytes.as_ref(), std::fs::read(file).unwrap());
    }
}

#[tokio::test]
async fn old_php_entry_links_keep_their_book_and_profile_parameters() {
    let site = Site::new();
    let app = librelula_web::original_site_app(None, &site.build, &site.images).unwrap();
    for path in [
        "/index.php?book=42",
        "/librelula/index.php?profile=abc&tab=reviews",
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            response.headers()["location"],
            format!("/?{}", path.split_once('?').unwrap().1)
        );
    }
}

#[tokio::test]
async fn original_server_never_exposes_the_repo_or_turns_missing_assets_into_html() {
    let site = Site::new();
    std::fs::write(site.root.join("private-test.txt"), b"not public").unwrap();
    let app = librelula_web::original_site_app(None, &site.build, &site.images).unwrap();
    for path in [
        "/.env",
        "/config.php",
        "/.git/HEAD",
        "/Cargo.toml",
        "/assets/missing.js",
        "/assets/%2e%2e/%2e%2e/private-test.txt",
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert!(
            matches!(
                response.status(),
                StatusCode::NOT_FOUND | StatusCode::BAD_REQUEST
            ),
            "{path}"
        );
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(!String::from_utf8_lossy(&body).contains("original-test"));
        assert!(!String::from_utf8_lossy(&body).contains("not public"));
    }
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/books")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.headers()["content-type"], "application/json");
}

#[test]
fn missing_original_build_is_an_error_not_a_silent_fallback_to_the_demo() {
    let site = Site::new();
    let result = librelula_web::original_site_app(None, &site.root.join("missing"), &site.images);
    assert!(result.is_err());
}

#[tokio::test]
async fn legacy_cover_path_serves_the_same_public_image() {
    let site = Site::new();
    std::fs::create_dir(site.images.join("covers")).unwrap();
    let bytes = include_bytes!("../../images/covers/manual_718902b5690eff2f.jpg");
    std::fs::write(site.images.join("covers/trenza.jpg"), bytes).unwrap();
    let app = librelula_web::original_site_app(None, &site.build, &site.images).unwrap();
    for path in [
        "/images/covers/trenza.jpg",
        "/librelula/images/covers/trenza.jpg?v=1",
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(response.headers()["content-type"], "image/jpeg");
        assert_eq!(
            response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .as_ref(),
            bytes
        );
    }
    for path in [
        "/librelula/images/covers/missing.jpg",
        "/librelula/images/logo.svg",
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
    }
}
