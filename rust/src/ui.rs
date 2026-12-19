use crate::{CatalogPage, CatalogQuery};
use leptos::prelude::*;

fn page_link(query: &CatalogQuery, page: u32) -> String {
    let mut url = reqwest::Url::parse("http://localhost/").expect("constant URL");
    url.query_pairs_mut()
        .append_pair("search", &query.search)
        .append_pair("page", &page.to_string())
        .append_pair("page_size", &query.page_size.to_string());
    format!("/?{}", url.query().unwrap_or_default())
}

pub fn render(query: &CatalogQuery, result: Result<&CatalogPage, &str>) -> String {
    let summary = match result {
        Ok(page) => format!(
            "{} libros · página {} de {}",
            page.total,
            page.page,
            page.total_pages.max(1)
        ),
        Err(_) => "El catálogo no está disponible en este momento".to_owned(),
    };
    let error = result.err().map(|message| view! {
        <section class="notice" role="alert"><h2>"No hemos podido abrir el catálogo"</h2><p>{message.to_owned()}</p><a href="/">"Volver a intentar"</a></section>
    });
    let empty = result.ok().filter(|page| page.books.is_empty()).map(|_| view! {
        <section class="notice"><h2>"Esta búsqueda aún no tiene historia"</h2><p>"Prueba otro título o autor, o vuelve a explorar el catálogo."</p><a href="/">"Ver todos los libros"</a></section>
    });
    let cards = result.ok().map(|page| page.books.iter().map(|book| {
        let cover = book.cover.as_deref().and_then(|value| reqwest::Url::parse(value).ok())
            .filter(|url| url.scheme() == "https" && url.username().is_empty() && url.password().is_none())
            .map(|url| url.to_string());
        let image = cover.map(|url| view! { <img src=url alt=format!("Portada de {}", book.title) loading="lazy" width="180" height="270" referrerpolicy="no-referrer"/> });
        let year = book.year.as_ref().map(|value| value.as_str().map(str::to_owned).unwrap_or_else(|| value.to_string())).unwrap_or_default();
        view! {
            <article class="book-card">
                <div class="cover-well">
                    <div class="cover-fallback" aria-hidden="true"><span>"L"</span><small>"Librélula"</small></div>
                    {image}
                </div>
                <div class="book-meta"><span>{book.genre.clone().filter(|value| !value.is_empty()).unwrap_or_else(|| "Literatura".to_owned())}</span><span>{year}</span></div>
                <h3>{book.title.clone()}</h3><p class="author">{book.author.clone()}</p>
            </article>
        }
    }).collect_view());
    let previous = result.ok().filter(|page| page.page > 1).map(|page| {
        view! {
            <a class="page-link" rel="prev" href=page_link(query, page.page - 1)>"← Anterior"</a>
        }
    });
    let next = result.ok().filter(|page| u64::from(page.page) < page.total_pages && page.page < 10_000).map(|page| view! {
        <a class="page-link" rel="next" href=page_link(query, page.page + 1)>"Siguiente →"</a>
    });
    let html = view! {
        <html lang="es">
            <head>
                <meta charset="utf-8"/><meta name="viewport" content="width=device-width, initial-scale=1"/>
                <meta name="robots" content="noindex, nofollow"/>
                <title>"Librélula · Un lugar entre libros"</title>
                <link rel="stylesheet" href="/app.css"/>
            </head>
            <body>
                <a class="skip-link" href="#catalogo">"Saltar al catálogo"</a>
                <header class="topbar"><a class="brand" href="/" aria-label="Librélula, inicio"><span class="brand-mark" aria-hidden="true">"L"</span>"Librélula"</a><span class="version">"RUST · VERSIÓN EN DESARROLLO"</span></header>
                <main>
                    <section class="hero"><div class="hero-copy"><p class="eyebrow">"UN LUGAR ENTRE LIBROS"</p><h1>"Siempre hay una historia"<br/><em>"esperándote."</em></h1><p class="intro">"Encuentra ese libro que no puedes soltar. O déjate encontrar por uno que todavía no conoces."</p><a class="explore" href="#catalogo">"Explorar el catálogo ↓"</a></div><aside class="hero-note"><span class="note-number">"01 / EL CATÁLOGO"</span><p>"Para quienes viven"<br/>"más de una vida."</p><div class="book-spines" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></div><small>"Tus historias, a tu ritmo."</small></aside></section>
                    <section id="catalogo" class="catalog-section" aria-labelledby="catalog-title">
                        <div class="section-heading"><div><p class="eyebrow">"DESCUBRE TU PRÓXIMA LECTURA"</p><h2 id="catalog-title">"Entre páginas"</h2></div><span class="read-only">"Solo lectura · datos del catálogo existente"</span></div>
                        <form class="search-form" action="/" method="get" role="search"><div class="search-field"><label for="search">"Título, autor o palabra clave"</label><input id="search" name="search" type="search" value=query.search.clone() maxlength="160" placeholder="¿Qué te apetece leer?"/></div><input type="hidden" name="page_size" value=query.page_size.to_string()/><button type="submit">"Buscar libros"<span aria-hidden="true">" ↗"</span></button><a class="clear-link" href="/#catalogo">"Limpiar"</a></form>
                        <p class="results-summary" aria-live="polite">{summary}</p>
                        {error}{empty}<div class="book-grid">{cards}</div>
                        <nav class="pagination" aria-label="Páginas del catálogo">{previous}{next}</nav>
                    </section>
                </main>
                <footer><span class="footer-brand">"Librélula"</span><p>"Hecha para perderte entre libros, no entre pestañas."</p><small>"Prueba local en Rust. Cuentas y biblioteca personal todavía no migradas. Sin PDF ni EPUB."</small></footer>
            </body>
        </html>
    }.to_html();
    format!("<!doctype html>{html}")
}
