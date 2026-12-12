import { recordarConversacion } from '@/lib/ultimo-chat';
import { SESSION_COOKIE, redirectToZone } from '@praxis/commons/auth';
import { type NextRequest, NextResponse } from 'next/server';

/**
 * El guard único de la aplicación.
 *
 * Solo mira si hay cookie de sesión: no la valida. La valida la API en cada petición, y
 * `requireSession()` manda al login cuando la cookie ya no sirve. Así el guard no cuesta
 * ninguna llamada de red.
 */

const LOGIN_PATH = '/auth/login';

/** Pantallas que solo tienen sentido sin sesión: con ella, se va a la aplicación. */
const SOLO_INVITADOS = new Set(['/', '/auth/login']);

const DESTINO_TRAS_ENTRAR = '/projects';

/** ⚠️ Una sección privada nueva se añade aquí o se sirve sin guard. */
const PREFIJOS_PRIVADOS = ['/assistant', '/chat', '/admin', '/main', '/projects', '/ayuda'];

const REDIRECCIONES_EXACTAS: Record<string, string> = {
  /* El panel dejó de tener pantalla propia: los proyectos tienen la suya y lo
     que queda bajo `/main/*` es la cuenta. */
  '/main': '/projects',
  /* Cortesía: la pantalla pasó de `perfil` a `profile` y los marcadores viejos
     no se pueden corregir desde aquí. */
  '/main/perfil': '/projects',
  /* 🚫 La pantalla de perfil se retiró: ahora es un panel de la barra lateral
     (`PerfilEnBarra`), que se abre presionando tu nombre y correo. */
  '/main/profile': '/projects',
  /**
   * «Roles y permisos» de la barra lateral no es una pantalla: los papeles son
   * de una organización y viven en la pestaña de Equipo.
   *
   * 🔴 Era un `page.tsx` con `redirect()`, y encima **a una ruta que no
   * existe** (`/main/organizations/:id/roles`): pagaba los 44 KB y las dos
   * llamadas al gateway de la nota de arriba para terminar en un 404. Podía
   * estar ahí porque necesitaba la organización activa para componer el
   * destino; ya no la necesita, así que baja aquí.
   */
  '/main/roles': '/main/team?tab=roles',
};

function esPrivada(pathname: string): boolean {
  return PREFIJOS_PRIVADOS.some(
    (prefijo) => pathname === prefijo || pathname.startsWith(`${prefijo}/`),
  );
}

/**
 * Con `LOGIN_DIRECTO=kyloo`, `/auth/login` no se enseña: salta al proveedor. Praxis no tiene
 * contraseñas ni registro propios, así que una pantalla intermedia con un solo botón es un paso de
 * más. Con `?error=` sí se enseña —es donde se cuenta qué falló—; sin esa excepción, un fallo del
 * proveedor volvería a empezar solo, en bucle.
 */
function loginDirecto(request: NextRequest): NextResponse | null {
  const proveedor = process.env.LOGIN_DIRECTO;
  if (!proveedor || request.nextUrl.pathname !== LOGIN_PATH) return null;
  if (request.nextUrl.searchParams.has('error')) return null;
  const next = request.nextUrl.searchParams.get('next');
  const destino = next?.startsWith('/') && !next.startsWith('//') ? next : null;
  const ruta = `/api/auth/${encodeURIComponent(proveedor)}/start${
    destino ? `?redirect=${encodeURIComponent(destino)}` : ''
  }`;
  return redirectToZone(request, ruta);
}

export function proxy(request: NextRequest): NextResponse {
  const { pathname } = request.nextUrl;
  const haySesion = request.cookies.has(SESSION_COOKIE);

  if (SOLO_INVITADOS.has(pathname)) {
    if (haySesion) return redirectToZone(request, DESTINO_TRAS_ENTRAR);
    return loginDirecto(request) ?? NextResponse.next();
  }

  if (!esPrivada(pathname)) return NextResponse.next();
  if (!haySesion) return redirectToZone(request, LOGIN_PATH);

  const response = NextResponse.next();
  recordarConversacion(request, response);

  const destino = REDIRECCIONES_EXACTAS[pathname];
  return destino ? redirectToZone(request, destino) : response;
}

export const config = {
  matcher: [
    '/',
    '/((?!_next/static|_next/image|favicon.ico|fonts/|api/|sw\\.js|\\.well-known/).*)',
  ],
};
