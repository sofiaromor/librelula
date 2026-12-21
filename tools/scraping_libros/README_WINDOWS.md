# Scraper local de libros para Librélula

Esta herramienta recopila metadatos públicos de fichas de libros y genera un
archivo para revisión. No escribe directamente en Supabase ni publica libros.

El scraper se ejecuta únicamente en tu ordenador. React y Vercel no necesitan
Python.

## 1. Abrir PowerShell

Sitúate en esta carpeta:

```powershell
cd C:\Users\sofia\Desktop\libr-lula-original-github\tools\scraping_libros
```

## 2. Crear el entorno de Windows

```powershell
py -m venv .venv
Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass
.\.venv\Scripts\Activate.ps1
python -m pip install --upgrade pip
pip install -r .\requirements.txt
```

La carpeta `.venv` es local, está ignorada por Git y no debe compartirse en un
ZIP.

## 3. Ejecutar una prueba de una página

```powershell
New-Item -ItemType Directory -Force .\salidas | Out-Null
scrapy crawl libro -a max_paginas=1 -O .\salidas\libros.json
```

El proyecto respeta `robots.txt`, usa una sola petición simultánea y espera
entre solicitudes. Si el sitio no permite el rastreo, la herramienta no intenta
saltarse esa limitación.

## 4. Preparar el archivo para Librélula

```powershell
python .\scripts\preparar_importacion.py `
    .\salidas\libros.json `
    .\salidas\librelula_import.json --verificar-portadas
```

El segundo archivo:

- normaliza ISBN y páginas;
- adapta géneros conocidos a la taxonomía de Librélula;
- conserva edición y URL de procedencia;
- detecta duplicados internos;
- marca errores y avisos;
- valida resolución y proporción de las imágenes y calcula el fondo desde sus píxeles;
- bloquea cubiertas que no se pueden validar, sinopsis insuficientes y sagas contradictorias.

La validación de imagen no demuestra que sea la cubierta correcta: coteja título,
ISBN y frontal con la editorial. Para corregir datos, añade `--revisiones revisiones.json`.
El JSON usa el ISBN como clave y requiere `source` (URL HTTPS de evidencia). Admite
`author`, `edition`, `synopsis`, `cover`, `saga_name` y `saga_number`. Usa `null`
para un universo compartido sin número de tomo. La edición y la encuadernación
son campos distintos. No cargues un lote sin comparar sus ISBN y obras con el
catálogo existente. Las sugerencias de lectura se calculan en la web a partir
de la sinopsis guardada; no se importan como metadatos editoriales.

## 5. Salir del entorno

```powershell
deactivate
```

En el importador de administración de Librélula, compara el JSON con el catálogo
antes de seleccionar y confirmar las altas. Preparar o comparar no publica fichas.
