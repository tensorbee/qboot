"""Serialized coherent-source checks; stop on the first failure and retain logs."""
from pathlib import Path
import hashlib,json,os,signal,subprocess,time
base=Path(__file__).resolve().parent
out=base/'focused-remaining'
out.mkdir(exist_ok=False)
root=base.parents[2]
def snapshot():
 names=subprocess.check_output(['git','ls-files','--cached','--others','--exclude-standard'],cwd=root,text=True).splitlines()
 return [{'path':n,'sha256':hashlib.sha256((root/n).read_bytes()).hexdigest()} for n in sorted(names) if not n.startswith('handover/') and (root/n).is_file()]
steps=[
 ('classification-remaining',['cargo', 'test', '-p', 'qboot-core', '--test', 'feature_assurance_classifications', '--', '--skip', 'a_valid_negative_question_survives_another_findings_evidence_correction', '--skip', 'a_custom_classification_reviewer_cannot_omit_the_required_lens_instructions', '--skip', 'an_honest_uncertain_projection_is_not_retried_into_a_pass', '--skip', 'an_initial_lens_retry_consumes_the_remaining_correction_budget', '--skip', 'changing_sources_during_either_question_component_prevents_publication', '--skip', 'classification_repairs_keep_the_complete_candidate_failures_and_history', '--skip', 'classification_request_budget::actual_guard_classification_candidate_fits_every_complete_blind_review', '--skip', 'a_small_classification_unit_keeps_the_complete_real_packet_and_every_surface', '--skip', 'classification_request_budget::fixed_classification_trace_rules_cannot_become_owner_decisions', '--skip', 'classification_request_budget::missing_id_corrector_receives_the_exact_empty_eligible_set_without_changing_the_finding', '--skip', 'a_classification_question_needs_a_complete_named_assessment_and_stays_unanswered', '--skip', 'custom_correctors_keep_full_sources_candidate_failure_table_and_binding_rules', '--skip', 'custom_question_prompts_keep_complete_scope_sources_and_review_instructions', '--skip', 'guard_budget::one_guard_keeps_complete_classification_inputs_within_each_request_limit', '--skip', 'guard_applicability_contract::guard_relevance_binds_the_selected_definition_sources_and_status', '--skip', 'guard_budget::held_guard_focus_obeys_its_own_bound_and_refuses_byte_or_mode_rebasing', '--skip', 'guard_evidence_rejection::negative_support_blocks_acceptance_even_with_remaining_valid_replies', '--skip', 'guard_evidence_rejection::oversized_support_request_stops_before_http_without_truncating_its_prompt', '--skip', 'guard_evidence_rejection::unexpected_support_prose_uses_original_retry_budget_without_output_rewriting', '--skip', 'guard_focus::complete_assurance_budget_uses_compact_json_without_losing_guard_sources', '--skip', 'guard_evidence_support::clean_guard_meanings_require_separate_source_bound_evidence_reviews', '--skip', 'guard_evidence_support::engine_binds_whole_reviewed_claim_without_asking_qwen_to_copy_it', '--skip', 'guard_evidence_rejection::unrelated_literal_evidence_or_unknown_support_cannot_admit_a_clean_meaning', '--skip', 'guard_producer::guard_review_scopes_require_frozen_sources_without_execution_authority', '--skip', 'guard_producer::complete_invalid_guard_review_retry_stops_before_http_without_truncation', '--skip', 'guard_producer::guard_meaning_uncertainty_cannot_pass_empty_blind_reviews', '--skip', 'guard_producer::one_guard_proposal_has_complete_sources_blind_reviews_and_field_meanings', '--skip', 'guard_producer::uncertain_guard_question_has_separate_option_and_prose_reviews_without_an_answer', '--skip', 'guard_focus::inspection_keeps_the_whole_guard_and_task_without_model_or_writes', '--skip', 'guard_source_view::guard_meanings_use_exact_original_source_frames_with_separate_versions', '--skip', 'guard_source_view::guard_scope_fact_is_compared_to_wrong_proposed_enum_without_model_verdict', '--skip', 'guard_producer::guard_source_mode_changes_during_author_critic_or_meaning_stop_publication', '--skip', 'initial_transport_backoffs_do_not_restart_for_a_corrector', '--skip', 'held_surface_inputs_preserve_skill_text_and_refuse_changed_original_witnesses', '--skip', 'guard_producer::retained_guard_records_reject_rehashed_meaning_source_and_call_substitutions', '--skip', 'invalid_question_components_retry_within_limits_and_never_repair_the_author', '--skip', 'oversized_complete_classification_requests_stop_before_http', '--skip', 'invalid_critic_evidence_uses_a_small_correction_with_actual_wire_provenance', '--skip', 'oversized_corrector_requests_stop_before_http_with_the_whole_packet_retained', '--skip', 'guard_structured_support::structured_support_keeps_actual_json_separate_from_fixed_engine_words', '--skip', 'population_inputs::empty_and_missing_registries_remain_distinct_without_any_coverage_claim', '--skip', 'population_inputs::held_population_refuses_outside_bytes_and_modes_without_rebasing_source_values', '--skip', 'population_inputs::every_original_surface_and_observed_registry_entry_is_bound_without_writes', '--skip', 'question_component_schema_substitution_stops_before_classification_authoring', '--skip', 'population_inputs::unanswered_classification_questions_keep_exact_source_identity_and_no_answer', '--skip', 'schema_views::an_impossible_missing_id_edit_has_a_refusal_only_generation_view', '--skip', 'refinement_stops_for_honest_refusal_or_exhausted_invalid_evidence', '--skip', 'schema_views::complete_trace_critics_generate_only_literal_evidence_without_changing_canonical_schema', '--skip', 'one_skill_applicability_proposal_keeps_complete_sources_and_separate_actual_reviews', '--skip', 'skill_controls::changing_a_source_during_meaning_review_prevents_publication', '--skip', 'skill_controls::a_valid_skill_owner_finding_keeps_severity_and_stops_without_inferred_policy', '--skip', 'skill_controls::custom_meaning_prompt_retains_each_fixed_field_and_complete_inputs', '--skip', 'skill_controls::custom_skill_critics_receive_exact_lenses_and_original_sources', '--skip', 'skill_controls::independent_meaning_uncertainty_cannot_be_accepted_after_empty_blind_reviews', '--skip', 'skill_controls::skill_scopes_require_original_witnesses_without_granting_execution']),
 ('population-leaf',['cargo','test','-p','qboot-core','--lib','population::index_tests']),
 ('shared-byte-preflight',['cargo','test','-p','qboot-core','--lib','surface::tests::']),
 ('catalogue-anchor',['cargo','test','-p','qboot-core','--lib','population_inspection_preserves_a_known_catalogue_authority_anchor']),
 ('strict-core-lint',['cargo','clippy','--jobs','1','-p','qboot-core','--all-targets','--','-D','warnings']),
 ('schema-sync',['cargo','xtask','schemas','--check']),
]

active=None
reports=[]
baseline=snapshot()
(out/'source-manifest.json').write_text(json.dumps(baseline,indent=2)+'\n')
def stop(s,f):raise KeyboardInterrupt('focused validation interrupted')
for s in (signal.SIGINT,signal.SIGTERM):signal.signal(s,stop)
try:
 for name,argv in steps:
  started=time.monotonic()
  with (out/(name+'.log')).open('xb') as f:
   active=subprocess.Popen(argv,cwd=root,env=dict(os.environ,RUSTUP_TOOLCHAIN='stable',CARGO_BUILD_JOBS='1',RUST_TEST_THREADS='4',CI='1',INSTA_UPDATE='no',QBOOT_GUARD_QUESTION_CAPTURE=str(out/'conditional-question-capture')),stdout=f,stderr=subprocess.STDOUT,start_new_session=True)
   code=active.wait(timeout=1800)
  report={'step':name,'exit':code,'elapsed_s':time.monotonic()-started}
  reports.append(report);(out/'results.json').write_text(json.dumps(reports,indent=2)+'\n');print(json.dumps(report),flush=True)
  assert code==0,report
  if name=='fixture-audit':
   baseline=snapshot()
   with (out/'producer-coherent-source-manifest-2.json').open('x') as f:json.dump(baseline,f,indent=2);f.write('\n')
finally:
 if active is not None and active.poll() is None:os.killpg(active.pid,signal.SIGKILL);active.wait()
 if 'baseline' in globals():
  match=baseline==snapshot()
  (out/'source-verification.json').write_text(json.dumps({'inputs':len(baseline),'allMatch':match},indent=2)+'\n')
  assert match,'Source changed during coherent validation'
