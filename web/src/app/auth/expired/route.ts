import { SESSION_COOKIE, getPublicOrigin } from '@praxis/commons/auth';
import { type NextRequest, NextResponse } from 'next/server';

/**
 * La sesión ya no vale (caducada o revocada): borra la cookie y manda al login.
 *
 * Existe porque el guard solo mira si **hay** cookie. Sin este paso, una cookie muerta
 * mandaría de `/projects` al login y del login de vuelta a `/projects`, en bucle.
 */
export function GET(request: NextRequest) {
  const response = NextResponse.redirect(new URL('/auth/login', getPublicOrigin(request)), 303);
  response.cookies.delete(SESSION_COOKIE);
  return response;
}
