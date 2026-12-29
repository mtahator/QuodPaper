//! Signatures per family and per reduction (design §5, *Done when*).
#![allow(clippy::unwrap_used, clippy::panic)]

use super::*;

fn s(latex: &str) -> Signature {
    match sign(latex) {
        Ok(s) => s,
        Err(e) => panic!("{latex}: {e}"),
    }
}

fn reduced<'a>(sig: &'a Signature, by: &[Reduction]) -> &'a Reduced {
    sig.reduced
        .iter()
        .find(|r| r.by == by)
        .unwrap_or_else(|| panic!("{} has no {by:?} form: {:?}", sig.normal, sig.reduced))
}

const LAPLACE: &str = "Lap(f) = 0";

#[test]
fn laplace_from_nabla_delta_and_the_sum_of_second_derivatives() {
    let forms = [
        r"\nabla^2 u = 0",
        r"\Delta \phi = 0",
        r"\frac{\partial^2 T}{\partial x^2} + \frac{\partial^2 T}{\partial y^2} + \frac{\partial^2 T}{\partial z^2} = 0",
        "∇²ψ = 0",
        r"\nabla \cdot \left( k \nabla T \right) = 0",
        r"k\left(\frac{\partial^2 T}{\partial x^2}+\frac{\partial^2 T}{\partial y^2}\right)=0",
    ];
    for f in forms {
        let sig = s(f);
        assert_eq!(sig.normal, LAPLACE, "{f}");
        assert_eq!(sig.family, Family::Laplace, "{f}");
        assert_eq!(sig.class.kind, PdeType::Elliptic, "{f}");
        assert_eq!(
            (sig.class.order, sig.class.linear, sig.class.transient),
            (2, true, false),
            "{f}"
        );
        assert!(sig.reduced.is_empty(), "{f}");
    }
    assert_eq!(
        s(forms[0]).hash,
        s(forms[2]).hash,
        "T, u and φ give the same form"
    );
    assert_eq!(s(forms[2]).class.dims, 3, "three directions written out");
    assert_eq!(s(forms[0]).class.dims, 0, "∇² does not say how many");
}

#[test]
fn the_hash_is_stable_across_builds() {
    // FNV-1a of the normal form: an index built today is read by a later build.
    assert_eq!(s(r"\Delta u = 0").hash, "5f34f06a471cfd14");
}

#[test]
fn poisson_without_its_source_is_laplace() {
    let p = s(r"\nabla^2 \varphi = -\frac{\rho}{\varepsilon_0}");
    assert_eq!(p.normal, "Lap(f) + s = 0");
    assert_eq!(p.family, Family::Poisson);
    let r = reduced(&p, &[Reduction::NoSource]);
    assert_eq!((r.normal.as_str(), r.family), (LAPLACE, Family::Laplace));
    let m = compare(&p, &s(r"\Delta u = 0")).unwrap();
    assert_eq!(
        m.how,
        How::Reduced {
            a: vec![Reduction::NoSource],
            b: vec![]
        }
    );
}

#[test]
fn helmholtz_with_k_zero_is_laplace() {
    let h = s(r"\nabla^2 u + k^2 u = 0");
    assert_eq!(h.normal, "Lap(f) + c*f = 0");
    assert_eq!(h.family, Family::Helmholtz);
    assert_eq!(h.class.kind, PdeType::Elliptic);
    let r = reduced(&h, &[Reduction::NoZerothOrder]);
    assert_eq!(r.family, Family::Laplace);
    // The modified (screened) equation is another form of the same family.
    let m = s(r"\Delta u - \kappa^2 u = 0");
    assert_eq!(m.normal, "Lap(f) - c*f = 0");
    assert_ne!(m.hash, h.hash);
    assert_eq!(
        compare(&h, &m).unwrap().how,
        How::Reduced {
            a: vec![Reduction::NoZerothOrder],
            b: vec![Reduction::NoZerothOrder]
        }
    );
}

#[test]
fn heat_transient_and_steady_reduce_to_laplace() {
    let heat = s(r"\rho c_p \frac{\partial T}{\partial t} = k \nabla^2 T + q");
    assert_eq!(heat.normal, "Dt(f) - c*Lap(f) + s = 0");
    assert_eq!(heat.family, Family::Diffusion);
    assert_eq!(
        heat.class,
        Class {
            order: 2,
            linear: true,
            kind: PdeType::Parabolic,
            transient: true,
            dims: 0
        }
    );
    assert_eq!(reduced(&heat, &[Reduction::Steady]).family, Family::Poisson);
    assert_eq!(
        reduced(&heat, &[Reduction::NoSource]).family,
        Family::Diffusion
    );
    let steady = reduced(&heat, &[Reduction::Steady, Reduction::NoSource]);
    assert_eq!(
        (steady.normal.as_str(), steady.family),
        (LAPLACE, Family::Laplace)
    );
    // The boundary element paper's equation meets the heat paper's after two named reductions.
    let bem = s(r"\nabla^2 \phi = 0");
    let m = compare(&heat, &bem).unwrap();
    assert_eq!(
        m.how,
        How::Reduced {
            a: vec![Reduction::Steady, Reduction::NoSource],
            b: vec![]
        }
    );
    assert_eq!(m.family, Family::Laplace);
    assert_eq!(Reduction::Steady.words(), "steady state");
}

#[test]
fn heat_in_other_notations_has_one_form() {
    let forms = [
        r"\frac{\partial T}{\partial t} = \alpha \nabla^2 T",
        r"\partial_t u = \kappa \Delta u",
        r"u_t = \alpha u_{xx}",
        r"\frac{\partial u}{\partial t} - D\frac{\partial^2 u}{\partial x^2} = 0",
    ];
    for f in forms {
        let sig = s(f);
        assert_eq!(sig.normal, "Dt(f) - c*Lap(f) = 0", "{f}");
        assert_eq!(sig.family, Family::Diffusion, "{f}");
        assert_eq!(sig.class.kind, PdeType::Parabolic, "{f}");
        assert_eq!(reduced(&sig, &[Reduction::Steady]).normal, LAPLACE, "{f}");
    }
    assert_eq!(s(forms[2]).class.dims, 1, "one direction written out");
}

#[test]
fn wave_is_hyperbolic_and_its_steady_state_is_laplace() {
    let w = s(r"\frac{\partial^2 u}{\partial t^2} = c^2 \nabla^2 u");
    assert_eq!(w.normal, "Dtt(f) - c*Lap(f) = 0");
    assert_eq!(w.family, Family::Wave);
    assert_eq!((w.class.kind, w.class.order), (PdeType::Hyperbolic, 2));
    assert_eq!(reduced(&w, &[Reduction::Steady]).normal, LAPLACE);
    assert_eq!(s(r"\ddot{u} = c^2 \Delta u").hash, w.hash);
}

#[test]
fn advection_diffusion_with_a_velocity_field() {
    let a = s(r"\frac{\partial c}{\partial t} + \mathbf{v}\cdot\nabla c = D \nabla^2 c");
    assert_eq!(a.normal, "Dt(f) - c*Lap(f) + c*Grad(f) = 0");
    assert_eq!(a.family, Family::AdvectionDiffusion);
    assert!(a.class.linear);
}

#[test]
fn burgers_is_nonlinear_in_both_notations() {
    let b = s(r"u_t + u u_x = \nu u_{xx}");
    assert_eq!(b.normal, "Dt(f) - c*Lap(f) + c*Adv(f,f) = 0");
    assert_eq!(b.family, Family::Burgers);
    assert!(!b.class.linear);
    let b2 = s(
        r"\frac{\partial u}{\partial t} + u\frac{\partial u}{\partial x} = \nu\frac{\partial^2 u}{\partial x^2}",
    );
    assert_eq!(b2.hash, b.hash);
}

#[test]
fn navier_stokes_and_stokes_name_velocity_and_pressure() {
    let ns = s(
        r"\frac{\partial \mathbf{u}}{\partial t} + (\mathbf{u}\cdot\nabla)\mathbf{u} = -\frac{1}{\rho}\nabla p + \nu\nabla^2\mathbf{u}",
    );
    assert_eq!(ns.normal, "Dt(f) - c*Lap(f) + c*Adv(f,f) + c*Grad(g) = 0");
    assert_eq!(ns.family, Family::NavierStokes);
    assert!(!ns.class.linear);
    assert_eq!(s(r"\frac{\partial \mathbf{u}}{\partial t} + \mathbf{u}\cdot\nabla\mathbf{u} = -\frac{1}{\rho}\nabla p + \nu\nabla^2\mathbf{u}").hash, ns.hash);
    let st = s(r"\nabla p = \mu \nabla^2 \mathbf{u}");
    assert_eq!(st.normal, "Lap(f) - c*Grad(g) = 0");
    assert_eq!(st.family, Family::Stokes);
}

#[test]
fn schrodinger_keeps_its_imaginary_unit() {
    let q = s(r"i\hbar\frac{\partial\psi}{\partial t} = -\frac{\hbar^2}{2m}\nabla^2\psi + V\psi");
    assert_eq!(q.normal, "I*Dt(f) + c*Lap(f) - c*f = 0");
    assert_eq!(q.family, Family::Schrodinger);
    assert_eq!(q.class.kind, PdeType::None);
    assert_ne!(
        q.hash,
        s(r"\frac{\partial\psi}{\partial t} = \nabla^2\psi").hash,
        "not the heat equation"
    );
}

#[test]
fn odes_are_initial_value_problems() {
    let logistic = s(r"\frac{dN}{dt} = rN\left(1-\frac{N}{K}\right)");
    assert_eq!(logistic.normal, "Dt(f) - c*f + c*f^2 = 0");
    assert_eq!(logistic.family, Family::OdeIvp);
    assert!(!logistic.class.linear);
    assert!(
        logistic.reduced.is_empty(),
        "no operator is left in its steady state"
    );
    let decay = s(r"\dot{x} = -a x");
    assert_eq!(decay.normal, "Dt(f) + c*f = 0");
    assert_eq!(decay.family, Family::OdeIvp);
    assert!(decay.class.linear);
}

#[test]
fn eigenproblems_linear_systems_and_least_squares() {
    let e = s(r"A\mathbf{x} = \lambda\mathbf{x}");
    assert_eq!(
        (e.normal.as_str(), e.family),
        ("M*f - c*f = 0", Family::Eigenproblem)
    );
    let l = s(r"\mathbf{K}\mathbf{u} = \mathbf{f}");
    assert_eq!(
        (l.normal.as_str(), l.family),
        ("M*f + s = 0", Family::LinearSystem)
    );
    let q = s(r"\min_{x} \|Ax - b\|_2^2");
    assert_eq!(
        (q.normal.as_str(), q.family),
        ("LeastSq(M*f + s)", Family::LeastSquares)
    );
    assert_eq!(
        s(r"\arg\min_{\mathbf{w}} \left\lVert X\mathbf{w} - \mathbf{y}\right\rVert^2").hash,
        q.hash
    );
}

#[test]
fn unrelated_equations_are_not_matched() {
    let laplace = s(r"\nabla^2 u = 0");
    let burgers = s(r"u_t + u u_x = \nu u_{xx}");
    let eigen = s(r"A\mathbf{x} = \lambda\mathbf{x}");
    let lsq = s(r"\min_{x} \|Ax - b\|_2^2");
    let heat = s(r"\frac{\partial T}{\partial t} = \alpha \nabla^2 T");
    let system = s(r"\mathbf{K}\mathbf{u} = \mathbf{f}");
    let logistic = s(r"\frac{dN}{dt} = rN\left(1-\frac{N}{K}\right)");
    for (a, b) in [
        (&laplace, &lsq),
        (&burgers, &eigen),
        (&heat, &system),
        (&laplace, &logistic),
        (&eigen, &system),
    ] {
        assert_eq!(compare(a, b), None, "{} / {}", a.normal, b.normal);
        assert!(distance(a, b) > 0.3, "{} / {}", a.normal, b.normal);
    }
    // Close forms are near: heat with and without a source.
    let near = distance(
        &heat,
        &s(r"\frac{\partial T}{\partial t} = \alpha \nabla^2 T + q"),
    );
    assert!(near > 0.0 && near < 0.3, "{near}");
}

#[test]
fn matches_go_through_shared_forms_then_the_family() {
    // Helmholtz and modified Helmholtz with a source meet when k = 0: Poisson.
    let a = s(r"\nabla^2 u + k^2 u = f");
    let b = s(r"\nabla^2 u - k^2 u = f");
    let m = compare(&a, &b).unwrap();
    assert_eq!(
        m.how,
        How::Reduced {
            a: vec![Reduction::NoZerothOrder],
            b: vec![Reduction::NoZerothOrder]
        }
    );
    assert_eq!(m.family, Family::Poisson);
    // Navier–Stokes with a body force is the one without, when the force is zero.
    let ns1 = s(
        r"\frac{\partial \mathbf{u}}{\partial t} + (\mathbf{u}\cdot\nabla)\mathbf{u} = -\nabla p + \nu\nabla^2\mathbf{u}",
    );
    let ns2 = s(
        r"\frac{\partial \mathbf{u}}{\partial t} + (\mathbf{u}\cdot\nabla)\mathbf{u} = -\nabla p + \nu\nabla^2\mathbf{u} + \mathbf{g}",
    );
    assert_eq!(
        compare(&ns1, &ns2).unwrap().how,
        How::Reduced {
            a: vec![],
            b: vec![Reduction::NoSource]
        }
    );
    // The linear and the nonlinear Schrödinger equation share no form, only the family.
    let linear =
        s(r"i\hbar\frac{\partial\psi}{\partial t} = -\frac{\hbar^2}{2m}\nabla^2\psi + V\psi");
    let nls = s(r"i\psi_t + \psi_{xx} + |\psi|^2\psi = 0");
    assert_eq!(nls.family, Family::Schrodinger);
    assert!(!nls.class.linear);
    let m = compare(&linear, &nls).unwrap();
    assert_eq!((m.how, m.family), (How::Family, Family::Schrodinger));
}

#[test]
fn what_is_no_equation_is_refused() {
    assert_eq!(sign("x^2 + y"), Err(SignError::NoUnknown));
    assert_eq!(sign("E = mc^2"), Err(SignError::NoUnknown));
    assert!(matches!(
        sign(r"\int_0^1 f\,dx = 1"),
        Err(SignError::Read(ReadError::Unsupported(_)))
    ));
    assert!(matches!(
        sign(r"\frac{\partial u}{\partial t} = (u"),
        Err(SignError::Read(_))
    ));
    assert!(matches!(sign(""), Err(SignError::Read(ReadError::Empty))));
}

/// Pairs that are printed the same but for their setting.
#[test]
fn how_a_formula_is_set_neither_makes_nor_breaks_a_match() {
    let same = [
        (r"\nabla^{2} u = 0", r"\boldsymbol{\nabla}^{2}\mathbf{u}=0,"),
        (
            r"\nabla^{2} u = 0",
            r"{\nabla}^{2}\underline{u}~=~0 \tag{12}",
        ),
        (r"\nabla^{2} u = 0", r"\nabla^{2}{\bf u}=0\,,\qquad(3)"),
        (r"\nabla^{2} u = 0", r"\nabla^{2} u = 0 \quad (2.1a)"),
        (
            r"\nabla^{2} u = 0",
            r"\begin{aligned} \nabla^{2} u = 0 \end{aligned}",
        ),
        (
            r"\nabla^2 u = f \text{ in } \Omega",
            r"\nabla^2 u = f\quad\mathrm{in}\ \Omega",
        ),
        (
            r"\nabla\cdot(k\nabla T)=0",
            r"\nabla\cdot\biggl(k\,\nabla{\rm T}\biggr)\hspace{1cm}=0",
        ),
        (
            r"u_t = \alpha u_{xx}",
            r"{\mathbf{u}}_{t}=\alpha{\bf u}_{x x}",
        ),
        (r"\mathbf{K}\mathbf{u} = \mathbf{f}", r"K u = f"),
        (
            r"\mathbf{K}\mathbf{u} = \mathbf{f}",
            r"\mathbf{Ku} = \mathbf{f}",
        ),
        (r"\Phi w = y", r"\boldsymbol{\Phi}\mathbf{w} = \mathbf{y}"),
        (
            r"\frac{\partial c}{\partial t} + \mathbf{v}\cdot\nabla c = D \nabla^2 c",
            r"\frac{\partial c}{\partial t} + v\cdot\nabla c = D \nabla^2 c.",
        ),
        (
            r"\min_{x} \|Ax - b\|^2",
            r"\min_{\mathbf x} ||\mathbf{A}\mathbf{x} - b||^2",
        ),
        (
            r"\nabla^2 u(\mathbf{x}) + k(\mathbf{p}) u = 0",
            r"\nabla^2 u(x) + k(p) u = 0",
        ),
    ];
    for (a, b) in same {
        assert_eq!(s(a).normal, s(b).normal, "{a} / {b}");
    }
}

/// Another sign, operator, index or exponent is another equation, however it is set.
#[test]
fn another_meaning_is_another_form() {
    let other = [
        (r"\nabla^2 u + k^2 u = 0", r"\nabla^2 u - k^2 u = 0"),
        (r"u_t = \alpha u_{xx}", r"u_t = -\alpha u_{xx}"),
        (r"u_t = \alpha u_{xx}", r"u_t = \alpha u_{x}"),
        (r"\nabla^2 u = 0", r"\nabla u = 0"),
        (r"\nabla^2 p = 0", r"\nabla\cdot p = 0"),
        (r"\ddot{u} = c^2 \Delta u", r"\dot{u} = c^2 \Delta u"),
        (r"u_t = u_{xx} + u^2", r"u_t = u_{xx} + u"),
        (r"u_t + \sqrt{u}^2 = 0", r"u_t + \sqrt{u^2} = 0"),
    ];
    for (a, b) in other {
        assert_ne!(s(a).normal, s(b).normal, "{a} / {b}");
    }
    // Words set upright are no product of letters, and a cube root is no square root.
    assert!(sign(r"{\rm div}(k\nabla u)=0").is_err());
    assert!(sign(r"u_t = \sqrt[3]{u}").is_err());
}
