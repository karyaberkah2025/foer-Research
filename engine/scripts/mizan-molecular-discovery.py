#!/usr/bin/env python3
"""MIZAN virtual hit generation and structure-based docking; research use only."""
from __future__ import annotations
import argparse, hashlib, itertools, json, math, os, statistics, subprocess, sys, tempfile, urllib.request
from datetime import datetime, timezone
from pathlib import Path
from urllib.parse import urlparse
from rdkit import Chem, rdBase
from rdkit.Chem import AllChem, Crippen, Descriptors, FilterCatalog, Lipinski, QED, rdMolDescriptors

SCHEMA = "MIZAN-INTEGRATED-COMPUTATIONAL-DRUG-DISCOVERY-v1"
PARENT_SMILES = "C#Cc1cccc(Nc2ncnc3cc(OCCOC)c(OCCOC)cc23)c1"
ARYL = ["F", "Cl", "N#C", "C1CC1", "FC(F)(F)", "CO", "NC(=O)", "C"]
ETHER = ["OCCOC", "OC", "OCCF", "OCCN1CCOCC1", "OCCN(C)C", "OCC1CC1", "OCCO"]
STRUCTURES = {
    "EGFR_WT_KINASE": {"pdb": "1M17", "chain": "A", "ligand": "AQ4", "url": "https://files.rcsb.org/download/1M17.pdb", "resolution": 2.60, "mutation_status": "NO_MUTATIONS_REPORTED"},
    "HER2_COUNTERSCREEN": {"pdb": "3PP0", "chain": "A", "ligand": "03Q", "url": "https://files.rcsb.org/download/3PP0.pdb", "resolution": 2.25, "mutation_status": "THREE_MUTATIONS_REPORTED"},
}
DISEASE = {
    "disease_id": "adult-glioblastoma",
    "disease_name": "Recurrent adult glioblastoma",
    "subgroup": "EGFRvIII-positive research subgroup; retain intratumoral heterogeneity and antigen-loss status",
    "unmet_need": "Recurrent glioblastoma remains a high-unmet-need research area. Salvage options exist, but no universally accepted second-line standard has been established and outcomes remain poor.",
    "evidence_sources": [
        {"id": "NCI-ADULT-CNS-PDQ", "url": "https://www.cancer.gov/types/brain/hp/adult-brain-treatment-pdq"},
        {"id": "SNO-EANO-GBM-2025", "url": "https://academic.oup.com/neuro-oncology/article/27/11/2751/8237727"},
        {"id": "ASCO-SNO-RECURRENT-GBM", "url": "https://ascopubs.org/doi/10.1200/JCO.21.02036"},
    ],
}

def pains_catalog():
    params = FilterCatalog.FilterCatalogParams()
    for item in (FilterCatalog.FilterCatalogParams.FilterCatalogs.PAINS_A,
                 FilterCatalog.FilterCatalogParams.FilterCatalogs.PAINS_B,
                 FilterCatalog.FilterCatalogParams.FilterCatalogs.PAINS_C):
        params.AddCatalog(item)
    return FilterCatalog.FilterCatalog(params)

def enumerate_library():
    catalog, unique = pains_catalog(), {}
    for aryl in ARYL:
        for left in ETHER:
            for right in ETHER:
                raw = f"{aryl}c1cccc(Nc2ncnc3cc({left})c({right})cc23)c1"
                mol = Chem.MolFromSmiles(raw)
                if mol is None:
                    raise RuntimeError(f"invalid enumerated SMILES: {raw}")
                smiles = Chem.MolToSmiles(mol, canonical=True)
                if smiles in unique:
                    raise RuntimeError("fragment grammar emitted a duplicate canonical structure")
                alerts = []
                match = catalog.GetFirstMatch(mol)
                if match: alerts.append(match.GetDescription())
                mw, logp = float(Descriptors.MolWt(mol)), float(Crippen.MolLogP(mol))
                tpsa, hbd = float(rdMolDescriptors.CalcTPSA(mol)), int(Lipinski.NumHDonors(mol))
                rotb, qed = int(Lipinski.NumRotatableBonds(mol)), float(QED.qed(mol))
                if mw > 500: alerts.append("MW_ABOVE_500")
                if logp < -0.5 or logp > 5: alerts.append("CLOGP_OUTSIDE_HEURISTIC_RANGE")
                if tpsa > 95: alerts.append("TPSA_ABOVE_95")
                if hbd > 3: alerts.append("HBD_ABOVE_3")
                if rotb > 8: alerts.append("ROTATABLE_BONDS_ABOVE_8")
                key = hashlib.sha256(smiles.encode()).hexdigest()[:12]
                unique[smiles] = {
                    "candidate_id": f"MZ-{key}", "canonical_smiles": smiles,
                    "inchi_key": Chem.MolToInchiKey(mol),
                    "molecular_weight": round(mw, 4), "cLogP": round(logp, 4),
                    "TPSA_A2": round(tpsa, 4), "HBD": hbd,
                    "HBA": int(Lipinski.NumHAcceptors(mol)), "rotatable_bonds": rotb,
                    "QED": round(qed, 6), "structural_alerts": alerts,
                    "rule_filter_pass": not alerts,
                }
    if len(unique) != 392:
        raise RuntimeError(f"expected 392 unique structures, obtained {len(unique)}")
    return list(unique.values())

def choose(library, count):
    filtered = [item for item in library if item["rule_filter_pass"]]
    filtered.sort(key=lambda item: (-item["QED"], item["candidate_id"]))
    if len(filtered) < count:
        raise RuntimeError("not enough structures passed the declared heuristic filters")
    return filtered[:count]

def _validate_pdb_bytes(raw, label):
    if len(raw) < 1000 or not raw.startswith((b"HEADER", b"TITLE", b"REMARK", b"ATOM", b"HETATM")):
        raise RuntimeError(f"invalid PDB content from {label}")


def download_pdb(url, path, cache_dir=None, offline=False):
    cache_dir = Path(cache_dir or os.environ.get("MIZAN_PDB_CACHE_DIR", ".mizan/pdb-cache"))
    cache_name = Path(urlparse(url).path).name
    if not cache_name or cache_name in {".", ".."}:
        raise RuntimeError(f"cannot derive a safe PDB cache filename from {url}")
    cache_file = cache_dir / cache_name
    if cache_file.is_file():
        cached = cache_file.read_bytes()
        sidecar = cache_file.with_name(cache_file.name + ".sha256")
        try:
            _validate_pdb_bytes(cached, f"local cache {cache_file}")
            expected_digest = sidecar.read_text(encoding="ascii").strip()
            actual_digest = hashlib.sha256(cached).hexdigest()
            if len(expected_digest) != 64 or expected_digest != actual_digest:
                raise RuntimeError(f"local PDB cache digest mismatch: {cache_file}")
        except (OSError, RuntimeError):
            if offline:
                raise
        else:
            path.write_bytes(cached)
            return actual_digest, "LOCAL_CACHE"
    if offline:
        raise RuntimeError(f"offline mode requires a valid cached PDB and SHA-256 sidecar: {cache_file}")
    request = urllib.request.Request(url, headers={"User-Agent": "MIZAN-Research/1.0"})
    with urllib.request.urlopen(request, timeout=45) as response:
        raw = response.read()
    _validate_pdb_bytes(raw, url)
    cache_dir.mkdir(parents=True, exist_ok=True)
    temporary = cache_file.with_name(cache_file.name + ".tmp")
    temporary.write_bytes(raw)
    temporary.replace(cache_file)
    digest = hashlib.sha256(raw).hexdigest()
    sidecar = cache_file.with_name(cache_file.name + ".sha256")
    sidecar_temporary = sidecar.with_name(sidecar.name + ".tmp")
    sidecar_temporary.write_text(digest + "\n", encoding="ascii")
    sidecar_temporary.replace(sidecar)
    path.write_bytes(raw)
    return digest, "DOWNLOADED_AND_CACHED"

def run_meeko(command, label, timeout):
    try:
        return subprocess.run(command, check=True, capture_output=True, text=True, timeout=timeout)
    except subprocess.CalledProcessError as error:
        raise RuntimeError(
            f"{label} failed (exit {error.returncode})\n"
            f"stdout:\n{error.stdout or ''}\n"
            f"stderr:\n{error.stderr or ''}"
        ) from error


def receptor_altloc_variants(clean_pdb, chain_id, max_models=16):
    """Enumerate every observed alternate-location combination; never silently choose one."""
    sites = {}
    for line in clean_pdb.read_text(encoding="ascii", errors="replace").splitlines():
        if not line.startswith("ATOM  ") or line[21] != chain_id or line[16] == " ":
            continue
        residue_id = f"{line[21]}:{line[22:26].strip()}{line[26].strip()}"
        labels = sites.setdefault(residue_id, {})
        occupancies = labels.setdefault(line[16], [])
        try:
            occupancies.append(float(line[54:60]))
        except ValueError as error:
            raise RuntimeError(f"invalid alternate-location occupancy at {residue_id}") from error
    if not sites:
        return [{"model_id": "single", "choices": {}, "wanted_altloc": None, "mean_occupancies": {}}]
    model_count = math.prod(len(labels) for labels in sites.values())
    if model_count > max_models:
        raise RuntimeError(
            f"{chain_id} has {len(sites)} alternate-location sites and {model_count} combinations; "
            "review the structure rather than silently dropping conformers"
        )
    site_ids = sorted(sites)
    variants = []
    for labels in itertools.product(*(sorted(sites[site]) for site in site_ids)):
        choices = dict(zip(site_ids, labels))
        model_id = "_".join(f"{site.split(':', 1)[1]}{label}" for site, label in choices.items())
        wanted = ",".join(f"{site}={label}" for site, label in choices.items())
        occupancies = {
            site: round(statistics.mean(sites[site][label]), 3)
            for site, label in choices.items()
        }
        variants.append({
            "model_id": model_id,
            "choices": choices,
            "wanted_altloc": wanted,
            "mean_occupancies": occupancies,
        })
    return variants


def prepare_structure(spec, work, offline=False, cache_dir=None):
    from Bio.PDB import PDBIO, PDBParser, Select
    pdb = work / f"{spec['pdb']}.pdb"
    digest, source_mode = download_pdb(spec["url"], pdb, cache_dir=cache_dir, offline=offline)
    structure = PDBParser(QUIET=True).get_structure(spec["pdb"], str(pdb))
    model = next(structure.get_models())
    if spec["chain"] not in model:
        raise RuntimeError(f"{spec['pdb']} is missing chain {spec['chain']}")
    ligand_atoms = [atom.coord for chain in model if chain.id == spec["chain"] for residue in chain
                    if residue.id[0] != " " and residue.resname.strip() == spec["ligand"]
                    for atom in residue.get_atoms() if atom.element not in {"H", "D"}]
    if not ligand_atoms:
        raise RuntimeError(f"{spec['pdb']} is missing co-crystal ligand {spec['ligand']}")
    import numpy as np
    center = np.asarray(ligand_atoms, dtype=float).mean(axis=0).tolist()

    class ProteinChain(Select):
        def accept_chain(self, chain): return chain.id == spec["chain"]
        def accept_residue(self, residue): return residue.id[0] == " "
        # Preserve all alternate positions so Meeko can explicitly select each model.
        def accept_atom(self, atom): return atom.element not in {"H", "D"}

    clean = work / f"{spec['pdb']}-protein.pdb"
    writer = PDBIO()
    writer.set_structure(structure)
    writer.save(str(clean), ProteinChain())
    if clean.stat().st_size < 5000:
        raise RuntimeError("cleaned receptor is unexpectedly small")

    conformers = []
    for variant in receptor_altloc_variants(clean, spec["chain"]):
        receptor = work / f"{spec['pdb']}-{variant['model_id']}-receptor.pdbqt"
        command = [
            "mk_prepare_receptor.py", "--read_pdb", str(clean), "--write_pdbqt", str(receptor),
            "--box_center", *[str(round(float(x), 3)) for x in center],
            "--box_size", "24", "24", "24",
        ]
        if variant["wanted_altloc"] is not None:
            command.extend(["--wanted_altloc", variant["wanted_altloc"]])
        run_meeko(
            command,
            f"Meeko receptor preparation for {spec['pdb']} conformer {variant['model_id']}",
            timeout=180,
        )
        if not receptor.is_file() or receptor.stat().st_size < 1000:
            raise RuntimeError(f"Meeko did not create a usable receptor for {spec['pdb']} conformer {variant['model_id']}")
        conformers.append({
            "model_id": variant["model_id"],
            "choices": variant["choices"],
            "mean_occupancies": variant["mean_occupancies"],
            "receptor_sha256": hashlib.sha256(receptor.read_bytes()).hexdigest(),
            "receptor_path": receptor,
            "grid_center_angstrom": [round(float(x), 3) for x in center],
            "grid_size_angstrom": [24, 24, 24],
        })
    return {
        "pdb": spec["pdb"],
        "chain": spec["chain"],
        "resolution_angstrom": spec["resolution"],
        "mutation_status": spec["mutation_status"],
        "source_url": spec["url"],
        "sha256": digest,
        "grid_center_angstrom": [round(float(x), 3) for x in center],
        "grid_size_angstrom": [24, 24, 24],
        "altloc_policy": "ENUMERATE_ALL_OBSERVED_CHAIN_CONFORMATIONS",
        "altloc_model_count": len(conformers),
        "altloc_conformers": [{
            "model_id": item["model_id"],
            "choices": item["choices"],
            "mean_occupancies": item["mean_occupancies"],
            "receptor_sha256": item["receptor_sha256"],
        } for item in conformers],
        "receptors": conformers,
    }


def prepare_ligand(candidate, index, work):
    mol = Chem.MolFromSmiles(candidate["canonical_smiles"])
    if mol is None: raise RuntimeError("candidate SMILES failed to parse")
    mol = Chem.AddHs(mol)
    params = AllChem.ETKDGv3(); params.randomSeed = 20261217 + index
    if AllChem.EmbedMolecule(mol, params) != 0:
        raise RuntimeError(f"3D embedding failed for {candidate['candidate_id']}")
    if AllChem.MMFFHasAllMoleculeParams(mol):
        AllChem.MMFFOptimizeMolecule(mol, maxIters=300)
    else:
        AllChem.UFFOptimizeMolecule(mol, maxIters=300)
    sdf, pdbqt = work / f"{candidate['candidate_id']}.sdf", work / f"{candidate['candidate_id']}.pdbqt"
    writer = Chem.SDWriter(str(sdf)); writer.write(mol); writer.close()
    run_meeko(["mk_prepare_ligand.py", "-i", str(sdf), "-o", str(pdbqt)],
              "Meeko ligand preparation", timeout=90)
    if not pdbqt.is_file() or pdbqt.stat().st_size < 100:
        raise RuntimeError("Meeko did not create ligand PDBQT")
    return pdbqt

def dock_one(ligand, receptor, seed):
    from vina import Vina
    vina = Vina(sf_name="vina", cpu=1, seed=seed, verbosity=0)
    vina.set_receptor(str(receptor["receptor_path"]))
    vina.compute_vina_maps(center=receptor["grid_center_angstrom"], box_size=[24.0, 24.0, 24.0])
    vina.set_ligand_from_file(str(ligand))
    vina.dock(exhaustiveness=4, n_poses=3)
    score = float(vina.energies(n_poses=1)[0][0])
    if not math.isfinite(score): raise RuntimeError("Vina emitted a non-finite score")
    return {"vina_score_kcal_mol": round(score, 4), "exhaustiveness": 4, "poses_requested": 3, "seed": seed}

def dock_target(ligand, receptor_models, seed_base):
    scores = {}
    for index, receptor in enumerate(receptor_models):
        result = dock_one(ligand, receptor, seed_base + index)
        scores[receptor["model_id"]] = result["vina_score_kcal_mol"]
    values = list(scores.values())
    return {
        "vina_score_kcal_mol": round(statistics.median(values), 4),
        "median_vina_score_kcal_mol": round(statistics.median(values), 4),
        "minimum_vina_score_kcal_mol": round(min(values), 4),
        "maximum_vina_score_kcal_mol": round(max(values), 4),
        "conformer_scores": scores,
        "conformer_count": len(scores),
        "aggregation": "MEDIAN_ACROSS_ALL_EXPLICIT_ALTLOC_MODELS",
    }


def run(output, count, offline=False, cache_dir=None):
    """Execute the configured campaign using an explicit PDB cache policy."""
    if not 4 <= count <= 24:
        raise ValueError("docking candidate count must be 4..24")
    cache_dir = Path(cache_dir or os.environ.get("MIZAN_PDB_CACHE_DIR", ".mizan/pdb-cache"))
    library = enumerate_library()
    selected = choose(library, count)
    with tempfile.TemporaryDirectory(prefix="mizan-molecular-") as tmp:
        work = Path(tmp)
        receptor_data = {key: prepare_structure(spec, work, offline=offline, cache_dir=cache_dir) for key, spec in STRUCTURES.items()}
        receptor_models = {key: value["receptors"] for key, value in receptor_data.items()}
        parent = Chem.MolFromSmiles(PARENT_SMILES)
        control = {
            "candidate_id": "CTRL-ERLOTINIB", "canonical_smiles": Chem.MolToSmiles(parent, canonical=True),
            "inchi_key": Chem.MolToInchiKey(parent), "role": "KNOWN_INHIBITOR_REFERENCE_CONTROL",
            "descriptors": {"molecular_weight": round(Descriptors.MolWt(parent), 4),
                           "cLogP": round(Crippen.MolLogP(parent), 4),
                           "TPSA_A2": round(rdMolDescriptors.CalcTPSA(parent), 4),
                           "QED": round(QED.qed(parent), 6)},
        }
        molecules = [control] + selected
        prepared = [(item, prepare_ligand(item, i, work)) for i, item in enumerate(molecules)]
        rows = []
        for i, (item, ligand) in enumerate(prepared):
            row = {
                "candidate_id": item["candidate_id"], "canonical_smiles": item["canonical_smiles"],
                "inchi_key": item["inchi_key"],
                "descriptors": item.get("descriptors", {k: item[k] for k in
                    ("molecular_weight", "cLogP", "TPSA_A2", "HBD", "HBA", "rotatable_bonds", "QED") if k in item}),
                "property_alerts": item.get("structural_alerts", []), "docking": {},
            }
            for j, (target, models) in enumerate(receptor_models.items()):
                row["docking"][target] = dock_target(ligand, models, 9100 + i * 100 + j * 20)
            rows.append(row)
        ranked_all = sorted(rows, key=lambda r: (r["docking"]["EGFR_WT_KINASE"]["vina_score_kcal_mol"], r["candidate_id"]))
        control_row = next(row for row in rows if row["candidate_id"] == "CTRL-ERLOTINIB")
        ranked = [row for row in ranked_all if row["candidate_id"] != "CTRL-ERLOTINIB"]
        for rank, row in enumerate(ranked, 1): row["egfr_wt_vina_rank"] = rank
        report = {
            "schema_id": SCHEMA, "report_status": "COMPUTATIONAL_SCREEN_COMPLETED",
            "generated_at_utc": datetime.now(timezone.utc).isoformat(), "disease": DISEASE,
            "target_hypothesis": {
                "primary": "EGFR kinase-domain signalling in the EGFRvIII-positive recurrent adult glioblastoma research subgroup",
                "secondary_counter_screen": "HER2/ERBB2 kinase domain",
                "mechanistic_boundary": "PDB 1M17 is wild-type EGFR kinase domain, not EGFRvIII; this screen does not target the EGFRvIII-specific extracellular neoepitope.",
                "heterogeneity_warning": "EGFRvIII expression may be heterogeneous or lost under treatment pressure; EGFR-independent clones may persist.",
            },
            "structures": {
                key: {k: v for k, v in value.items() if k != "receptors"}
                for key, value in receptor_data.items()
            },
            "generation": {
                "scaffold": "4-anilinoquinazoline analogue hypothesis library inspired by an EGFR inhibitor chemotype",
                "enumeration_space": "8 x 7 x 7", "enumerated_unique_structures": len(library),
                "descriptor_filtered_count": sum(1 for item in library if item["rule_filter_pass"]),
                "docked_generated_candidates": len(ranked), "mizan_generated_structures": True,
                "candidate_generation_method": "RDKit fragment substitution enumeration and canonicalization",
                "global_novelty_status": "NOT_DATABASE_VERIFIED", "candidate_structures": ranked,
            },
            "reference_control": control_row, "ranked_by_egfr_wt_kinase_vina_score": ranked,
            "computational_methods": {
                "chemistry": f"RDKit {rdBase.rdkitVersion}; ETKDGv3; MMFF94 with UFF fallback; PAINS and physicochemical descriptor filters",
                "docking": "Meeko and AutoDock Vina; each EGFR score is the median across all explicitly enumerated receptor alternate-location models; exhaustiveness 4; 3 poses requested",
                "score_interpretation": "Vina scores are approximate docking-function outputs, not measured binding free energy, Ki, Kd, IC50 or cellular potency.",
                "selectivity": "HER2 scores are exploratory counter-screen outputs; different-receptor scores are not a calibrated selectivity ratio.",
            },
            "admet": {
                "status": "DESCRIPTOR_HEURISTICS_ONLY_FULL_ADMET_UNKNOWN",
                "bbb_penetration": "UNKNOWN_NOT_PREDICTED", "solubility": "UNKNOWN_NOT_PREDICTED",
                "permeability": "UNKNOWN_NOT_PREDICTED", "cyp_inhibition": "UNKNOWN_NOT_PREDICTED",
                "herg": "UNKNOWN_NOT_PREDICTED", "genotoxicity": "UNKNOWN_NOT_PREDICTED",
                "hepatotoxicity": "UNKNOWN_NOT_PREDICTED", "plasma_protein_binding": "UNKNOWN_NOT_PREDICTED",
                "warning": "MW, cLogP, TPSA, HBD/HBA and QED are descriptors, not ADMET or brain-exposure predictions.",
            },
            "falsification": {
                "mandatory_counterevidence": [
                    "1M17 is wild-type EGFR, not EGFRvIII or a patient-derived mutant kinase structure.",
                    "EGFRvIII heterogeneity and antigen loss can permit resistant tumour clones.",
                    "Static Vina docking is approximate and may not correlate with biological activity.",
                    "The HER2 cross-docking score is not a selectivity measurement.",
                    "No tumour penetration, CNS exposure, safety or clinical benefit has been established.",
                ],
                "refutation_tests": [
                    "Redock the native co-crystal ligand with verified bond orders; report heavy-atom RMSD and require <=2.0 A before relying on pose geometry.",
                    "Test multiple EGFR conformations and EGFRvIII-relevant constructs where structurally available.",
                    "Run orthogonal EGFR kinase and HER2 biochemical counter-screen assays.",
                    "Test EGFRvIII-positive and EGFRvIII-negative isogenic glioblastoma cell models with target-engagement readouts.",
                    "Measure CNS exposure, unbound brain/plasma ratio, permeability/efflux and full ADMET.",
                ],
            },
            "experimental_validation": {
                "wet_lab_execution_by_mizan": False, "status": "PROPOSED_NOT_EXECUTED",
                "next_protocol": [
                    "Synthesize and confirm identity/purity by LC-MS and NMR.",
                    "Run biochemical EGFR kinase concentration-response and HER2 counter-screen.",
                    "Test EGFRvIII-positive and negative isogenic cell models, viability and phospho-EGFR target engagement.",
                    "Measure CNS-relevant permeability and efflux.",
                    "Only after qualified in-vitro evidence, conduct supervised PK and toxicology studies.",
                ],
            },
            "governance": {
                "clinical_efficacy": "NOT_ESTABLISHED", "clinical_safety": "NOT_ESTABLISHED",
                "patient_benefit": "NOT_ESTABLISHED", "human_review_status": "PENDING_HUMAN_REVIEW",
                "human_disposition_status": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
                "exploration_authorization_required": False,
                "high_consequence_action_authorization_required": True,
                "human_use_status": "NOT_FOR_HUMAN_USE", "treatment_or_experiment_execution_authorized": False,
            },
            "provenance": {
                "disease_sources": DISEASE["evidence_sources"],
                "structure_sources": ["https://www.rcsb.org/structure/1M17", "https://www.rcsb.org/structure/3PP0"],
                "created_by": "MIZAN computational workflow; no wet-lab activity or experimental validation is claimed.",
            },
        }
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        return report

def self_test():
    library = enumerate_library()
    selected = choose(library, 12)
    assert len(library) == 392
    assert len({row["canonical_smiles"] for row in library}) == 392
    assert len({row["inchi_key"] for row in library}) == 392
    assert len(selected) == 12 and all(row["rule_filter_pass"] for row in selected)
    assert Chem.MolFromSmiles(PARENT_SMILES) is not None
    synthetic = [
        "ATOM      1  CA ACYS A 751      1.000   2.000   3.000  0.50 20.00           C",
        "ATOM      2  CA BCYS A 751      1.100   2.100   3.100  0.50 20.00           C",
        "ATOM      3  CA AASP A 831      4.000   5.000   6.000  0.50 20.00           C",
        "ATOM      4  CA BASP A 831      4.100   5.100   6.100  0.50 20.00           C",
    ]
    with tempfile.TemporaryDirectory(prefix="mizan-altloc-selftest-") as tmp:
        cache_dir = Path(tmp) / "pdb-cache"
        cache_dir.mkdir()
        cached_pdb = b"HEADER    MIZAN OFFLINE CACHE FIXTURE\n" + (b" " * 1200)
        (cache_dir / "1M17.pdb").write_bytes(cached_pdb)
        (cache_dir / "1M17.pdb.sha256").write_text(
            hashlib.sha256(cached_pdb).hexdigest() + "\n", encoding="ascii"
        )
        copied_pdb = Path(tmp) / "copied-1M17.pdb"
        digest, source_mode = download_pdb(
            "https://files.rcsb.org/download/1M17.pdb",
            copied_pdb, cache_dir=cache_dir, offline=True
        )
        assert source_mode == "LOCAL_CACHE"
        assert copied_pdb.read_bytes() == cached_pdb
        assert digest == hashlib.sha256(cached_pdb).hexdigest()
        (cache_dir / "1M17.pdb.sha256").write_text("0" * 64, encoding="ascii")
        try:
            download_pdb(
                "https://files.rcsb.org/download/1M17.pdb",
                Path(tmp) / "tampered-1M17.pdb", cache_dir=cache_dir, offline=True
            )
        except RuntimeError as error:
            assert "local PDB cache digest mismatch" in str(error)
        else:
            raise AssertionError("offline mode must reject a cache with a mismatched digest")
        try:
            download_pdb(
                "https://files.rcsb.org/download/3PP0.pdb",
                Path(tmp) / "missing-3PP0.pdb", cache_dir=cache_dir, offline=True
            )
        except RuntimeError as error:
            assert "offline mode requires a valid cached PDB" in str(error)
        else:
            raise AssertionError("offline mode must reject a missing local PDB cache")

        fixture = Path(tmp) / "altloc-fixture.pdb"
        fixture.write_text("\n".join(synthetic) + "\n", encoding="ascii")
        variants = receptor_altloc_variants(fixture, "A")
        assert len(variants) == 4
        assert {tuple(v["choices"].values()) for v in variants} == {
            ("A", "A"), ("A", "B"), ("B", "A"), ("B", "B")
        }
        assert all(v["wanted_altloc"] for v in variants)
    print(json.dumps({"self_test": "PASS", "rdkit_version": rdBase.rdkitVersion,
                      "altloc_models_tested": len(variants),
        "enumerated_unique": len(library), "property_filtered": sum(r["rule_filter_pass"] for r in library),
        "selected_for_docking": len(selected)}, indent=2))

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--offline", action="store_true", help="use only validated local PDB cache entries")
    parser.add_argument("--cache-dir", type=Path, default=Path(os.environ.get("MIZAN_PDB_CACHE_DIR", ".mizan/pdb-cache")))
    parser.add_argument("--max-candidates", type=int, default=12)
    parser.add_argument("--output", type=Path, default=Path(".mizan/gbm-egfr-computational-discovery.json"))
    args = parser.parse_args()
    if args.self_test:
        self_test(); return 0
    if not 4 <= args.max_candidates <= 24: parser.error("--max-candidates must be 4..24")
    try:
        report = run(args.output, args.max_candidates, offline=args.offline, cache_dir=args.cache_dir)
        print(json.dumps({"status": report["report_status"], "output": str(args.output),
            "enumerated": report["generation"]["enumerated_unique_structures"],
            "docked_generated": report["generation"]["docked_generated_candidates"],
            "egfr_altloc_models": report["structures"]["EGFR_WT_KINASE"]["altloc_model_count"],
            "top5": [{"id": r["candidate_id"], "median_score": r["docking"]["EGFR_WT_KINASE"]["median_vina_score_kcal_mol"],
                      "score_range": [r["docking"]["EGFR_WT_KINASE"]["minimum_vina_score_kcal_mol"],
                                      r["docking"]["EGFR_WT_KINASE"]["maximum_vina_score_kcal_mol"]]}
                     for r in report["ranked_by_egfr_wt_kinase_vina_score"][:5]]}, indent=2))
        return 0
    except Exception as exc:
        print(f"MIZAN molecular discovery failed closed: {type(exc).__name__}: {exc}", file=sys.stderr)
        return 1

if __name__ == "__main__":
    raise SystemExit(main())
