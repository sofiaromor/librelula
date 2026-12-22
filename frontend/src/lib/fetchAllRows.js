// Supabase devuelve como máximo 1.000 filas por consulta. Para leer una tabla
// entera hay que pedirla por tramos, avanzando por id: así no se saltan ni se
// repiten filas aunque se guarden otras entre un tramo y el siguiente.
export const ROWS_PER_REQUEST = 1000;

export async function fetchAllRows(client, table, columns) {
  const rows = [];
  let lastId = null;

  for (;;) {
    let query = client.from(table).select(columns);
    if (lastId !== null) query = query.gt("id", lastId);

    const { data, error } = await query
      .order("id", { ascending: true })
      .limit(ROWS_PER_REQUEST);

    // Un catálogo a medias daría por nuevos libros que ya existen.
    if (error) return { data: null, error };
    // Se para en el tramo vacío, no en el corto: el servidor puede tener un
    // límite menor que el pedido.
    if (!data?.length) return { data: rows, error: null };

    rows.push(...data);
    lastId = data[data.length - 1].id;
  }
}
