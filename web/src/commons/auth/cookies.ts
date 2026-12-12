/**
 * La cookie de sesión.
 *
 * Es un identificador **opaco** que pone la API de Rust (`HttpOnly`, `SameSite=Lax`) y que
 * el navegador devuelve solo. El frontend nunca la lee ni la firma: solo comprueba que
 * exista (`proxy.ts`) y la reenvía a la API cuando renderiza en el servidor.
 */
export const SESSION_COOKIE = 'praxis_session';
