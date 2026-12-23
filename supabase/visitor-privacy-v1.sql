-- Librélula · Privacidad para visitantes V1
--
-- Problema: con la clave pública de la web y sin iniciar sesión se podían leer
-- los correos de legacy_users, los perfiles y las bibliotecas completas.
--
-- Después de aplicarlo:
--   * Correos: nadie los lee desde la web, tampoco con sesión.
--   * Perfiles: solo con sesión.
--   * Bibliotecas: sin sesión solo se ven las opiniones publicadas (nota o
--     reseña), que es lo que muestra la ficha pública de un libro. Estado,
--     progreso y libros sin opinión quedan ocultos.
--
-- Con sesión, perfiles y bibliotecas se leen igual que antes.
-- No modifica datos ni borra políticas existentes. Se puede repetir.
-- Prueba: supabase/tests/visitor_privacy_rls.test.sql

-- ---------------------------------------------------------------------------
-- 1. Correos. Va en su propia transacción para que quede aplicado aunque la
--    segunda parte se detenga.
-- ---------------------------------------------------------------------------

begin;

revoke select on table public.legacy_users from public, anon, authenticated;
grant select (legacy_id, username, avatar) on public.legacy_users to anon;
grant select (legacy_id, username, avatar, bio) on public.legacy_users to authenticated;

commit;

-- ---------------------------------------------------------------------------
-- 2. Perfiles y bibliotecas.
--    Las políticas RESTRICTIVE se suman (AND) a las que ya existan, se llamen
--    como se llamen, y solo afectan al rol anon.
-- ---------------------------------------------------------------------------

begin;

do $$
declare
  target regclass;
begin
  foreach target in array array[
    'public.profiles'::regclass,
    'public.user_books'::regclass
  ] loop
    if not (select relrowsecurity from pg_class where oid = target) then
      raise exception
        'RLS está desactivado en %. Los correos ya están protegidos; perfiles y bibliotecas siguen como estaban.',
        target;
    end if;
  end loop;
end $$;

drop policy if exists profiles_visitors_none on public.profiles;
create policy profiles_visitors_none
on public.profiles
as restrictive
for select
to anon
using (false);

revoke select on table public.user_books from public, anon;
grant select on table public.user_books to authenticated;
grant select (id, legacy_user_id, book_id, score, notes, started_at, finished_at)
on public.user_books to anon;

drop policy if exists user_books_visitors_only_opinions on public.user_books;
create policy user_books_visitors_only_opinions
on public.user_books
as restrictive
for select
to anon
using (score is not null or nullif(btrim(notes), '') is not null);

commit;

-- Comprobación: las cuatro columnas deben salir en true.
select
  not has_column_privilege('anon', 'public.legacy_users', 'email', 'select')
    and not has_column_privilege('authenticated', 'public.legacy_users', 'email', 'select')
    as correos_ocultos,
  exists (
    select 1 from pg_policies
    where schemaname = 'public' and tablename = 'profiles'
      and policyname = 'profiles_visitors_none'
  ) as perfiles_solo_con_sesion,
  not has_column_privilege('anon', 'public.user_books', 'status', 'select')
    and not has_column_privilege('anon', 'public.user_books', 'progress', 'select')
    as progreso_oculto,
  exists (
    select 1 from pg_policies
    where schemaname = 'public' and tablename = 'user_books'
      and policyname = 'user_books_visitors_only_opinions'
  ) as solo_opiniones_publicas;

-- Para deshacer perfiles y bibliotecas (los correos no deben volver a abrirse):
--   drop policy profiles_visitors_none on public.profiles;
--   drop policy user_books_visitors_only_opinions on public.user_books;
--   grant select on table public.user_books to anon;
