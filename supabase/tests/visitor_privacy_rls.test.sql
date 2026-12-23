begin;

create extension if not exists pgtap with schema extensions;
set local search_path = public, extensions;

select plan(15);

insert into auth.users (id, email)
values
  ('50000000-0000-4000-8000-000000000001', 'privacidad-a@example.test'),
  ('50000000-0000-4000-8000-000000000002', 'privacidad-b@example.test')
on conflict (id) do nothing;

insert into public.legacy_users (legacy_id, username, email, avatar, bio, is_admin)
values
  (960000001, 'privacidad-a', 'privacidad-a@example.test', '', '', false),
  (960000002, 'privacidad-b', 'privacidad-b@example.test', '', '', false)
on conflict do nothing;

insert into public.profiles (id, legacy_id, username)
values
  ('50000000-0000-4000-8000-000000000001', 960000001, 'privacidad-a'),
  ('50000000-0000-4000-8000-000000000002', 960000002, 'privacidad-b')
on conflict (id) do update
set legacy_id = excluded.legacy_id, username = excluded.username;

insert into public.books (id, title, author)
values
  ('privacidad-1', 'Uno', 'Autora'),
  ('privacidad-2', 'Dos', 'Autora'),
  ('privacidad-3', 'Tres', 'Autora'),
  ('privacidad-4', 'Cuatro', 'Autora');

insert into public.user_books (legacy_user_id, book_id, status, progress, score, notes)
values
  (960000001, 'privacidad-1', 'completed', 100, 5, null),
  (960000001, 'privacidad-2', 'completed', 100, null, 'Me gustó'),
  (960000001, 'privacidad-3', 'reading', 40, null, null),
  (960000001, 'privacidad-4', 'reading', 10, null, '   ');

-- Visitante.
set local role anon;
select set_config('request.jwt.claims', '{"role":"anon"}', true);

select throws_ok('select email from public.legacy_users', '42501', null, 'visitante: sin correos');
select throws_ok('select * from public.legacy_users', '42501', null, 'visitante: sin fila completa');
select lives_ok('select legacy_id, username, avatar from public.legacy_users', 'visitante: firma de la reseña');
select is((select count(*)::int from public.profiles), 0, 'visitante: ningún perfil');
select results_eq(
  $$select book_id from public.user_books where book_id like 'privacidad-%' order by book_id$$,
  $$values ('privacidad-1'::text), ('privacidad-2')$$,
  'visitante: solo libros con nota o reseña'
);
select lives_ok(
  $$select id, legacy_user_id, score, notes, started_at, finished_at from public.user_books where book_id = 'privacidad-1'$$,
  'visitante: la consulta de la ficha pública funciona'
);
select throws_ok('select status from public.user_books', '42501', null, 'visitante: sin estado');
select throws_ok('select progress from public.user_books', '42501', null, 'visitante: sin progreso');
select throws_ok('select id from public.user_books where progress > 0', '42501', null, 'visitante: tampoco filtrando');

-- Con sesión.
reset role;
set local role authenticated;
select set_config(
  'request.jwt.claims',
  '{"role":"authenticated","sub":"50000000-0000-4000-8000-000000000001"}',
  true
);

select throws_ok('select email from public.legacy_users', '42501', null, 'con sesión: sin correos');
select lives_ok('select legacy_id, username, avatar, bio from public.legacy_users', 'con sesión: datos de los clubes');
select is(
  (select count(*)::int from public.profiles where legacy_id in (960000001, 960000002)),
  2, 'con sesión: perfiles como antes'
);
select is(
  (select count(*)::int from public.user_books where legacy_user_id = 960000001),
  4, 'con sesión: tu biblioteca completa'
);
select lives_ok(
  $$update public.user_books set progress = 50 where legacy_user_id = 960000001 and book_id = 'privacidad-3'$$,
  'con sesión: actualizar progreso no falla'
);
select is(
  (select progress from public.user_books where legacy_user_id = 960000001 and book_id = 'privacidad-3'),
  50, 'con sesión: el progreso se guarda'
);

reset role;
select * from finish();
rollback;
