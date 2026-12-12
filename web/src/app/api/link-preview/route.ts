import { getSession } from '@praxis/commons/auth';
import { obtenerPreviewDeEnlace } from '@praxis/commons/api/link-preview';
import { NextResponse } from 'next/server';

/**
 * Vista previa de un enlace (título, descripción, imagen) para las tarjetas del editor.
 *
 * Solo con sesión, y por `obtenerPreviewDeEnlace`, que lleva el guard SSRF y el corte de tiempo: el
 * servidor sale a internet en nombre de quien pregunta. Responde con el sobre `{ data }` que lee
 * `VistaTarjeta`; sin vista previa, `data: null` (no es un error: no todas las páginas la tienen).
 */
export async function GET(request: Request) {
  if (!(await getSession())) {
    return NextResponse.json({ error: { code: 'UNAUTHORIZED', message: 'Sin sesión' } }, { status: 401 });
  }
  const url = new URL(request.url).searchParams.get('url') ?? '';
  const data = url ? await obtenerPreviewDeEnlace(url) : null;
  return NextResponse.json({ data });
}
