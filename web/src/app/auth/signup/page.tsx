import { redirect } from 'next/navigation';

/** Entrar y registrarse son lo mismo (el proveedor crea la cuenta la primera vez): marcadores viejos. */
export default function SignupPage() {
  redirect('/auth/login');
}
