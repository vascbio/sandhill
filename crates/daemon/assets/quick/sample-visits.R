# Synthetic longitudinal designs. As in stats.R, treat days as categories.
visit_change_sd <- function(sd,rho) sd*sqrt(2*(1-rho))

plan_seed <- function(expr) {
  before <- get0(".Random.seed",.GlobalEnv,inherits=FALSE)
  kind <- RNGkind()
  on.exit({
    do.call(RNGkind,as.list(kind))
    if(!is.null(before)) assign(".Random.seed",before,.GlobalEnv) else
      if(exists(".Random.seed",.GlobalEnv,inherits=FALSE)) rm(".Random.seed",envir=.GlobalEnv)
  })
  set.seed(1831,kind="L'Ecuyer-CMRG",normal.kind="Inversion",sample.kind="Rejection")
  force(expr)
}

plan_interval <- function(hit,B) {
  p <- hit/B
  h <- qnorm(.975)
  half <- h*sqrt(p*(1-p)/B+h^2/(4*B^2))/(1+h^2/B)
  mid <- (p+h^2/(2*B))/(1+h^2/B)
  c(mid-half,mid+half)
}

# A trial returns a logical vector (NA for a failed fit). Keep all trials
# in the denominator. Separate the search from confirmation and neighbours.
plan_search <- function(trial,start,target,fixed,limit,slow=FALSE,minimum=3L) {
  saved <- new.env(parent=emptyenv())
  point <- function(n,final=FALSE) {
    B <- if(final) 20000L else if(slow) 200L else 3000L
    key <- paste(n,B)
    if(is.null(saved[[key]])) {
      set.seed(1831L+n+if(final) 10000L else 0L)
      hit <- trial(n,B)
      yes <- sum(hit,na.rm=TRUE)
      saved[[key]] <- list(n=n,p=yes/B,yes=yes,failed=sum(is.na(hit)),interval=plan_interval(yes,B))
    }
    saved[[key]]
  }
  hi <- max(minimum,min(limit,ceiling(start)))
  lo <- minimum-1L
  while(point(hi)$p<target) {
    if(hi>=limit) stop(sprintf("No supported count reached the target through %d per group. Review the effect and missing values.",limit))
    lo <- hi
    hi <- min(limit,ceiling(hi*1.4))
  }
  while(hi-lo>1L) {
    m <- floor((lo+hi)/2)
    if(point(m)$p<target) lo <- m else hi <- m
  }
  n <- hi
  while(point(n,TRUE)$p<target) {
    if(n>=limit) stop("The simulation could not confirm the target within the search range.")
    n <- n+1L
  }
  while(n>minimum && point(n-1L,TRUE)$p>=target) n <- n-1L
  z <- point(n,TRUE)
  if(z$failed>1000L) stop("Over 5% of studies could not be analysed. Review missing values and the design.")
  counts <- intersect(n+(-1:1),minimum:limit)
  near <- vapply(counts,function(i) sprintf("%d: %.2f%%",i,100*point(i,TRUE)$p),"")
  z$evidence <- sprintf("%d of 20,000 studies detected the difference. Wilson 95%% interval %.2f–%.2f%%. Simulation SE %.2f points. %d untestable studies counted as misses.%s",
    z$yes,100*z$interval[1],100*z$interval[2],100*sqrt(z$p*(1-z$p)/20000),z$failed,
    if(z$interval[1]<=target) " Borderline. The minimum is uncertain." else "")
  z$neighbours <- paste("Power by count per group",paste(near,collapse=", "))
  z$fixed_power <- point(fixed,TRUE)$p
  grid <- sort(unique(c(counts,fixed,if(!slow) round(seq(minimum,min(limit,max(n,fixed)*1.1),length.out=12)) else hi)))
  z$curve <- lapply(grid,function(i) {
    item <- point(i,i %in% c(counts,fixed))
    list(n=i,p=item$p)
  })
  z$power <- z$p
  z
}

# Same fixed effects, REML, subject definition and degrees of freedom
# as sandhill_stats$two_way. Fit only the model for the chosen question.
visit_fit <- function(x,key) {
  k <- ncol(x)
  g <- rep(1:2,each=nrow(x)/2)
  d <- data.frame(value=as.vector(x),subject=factor(paste(g,seq_len(nrow(x)),sep="\r")),
                  a=factor(rep(seq_len(k),each=nrow(x))),b=factor(g))
  d <- droplevels(d[is.finite(d$value),])
  if(any(table(d$a,d$b)==0) || nlevels(d$a)!=k || nlevels(d$b)!=2) return(NA_real_)
  d$value <- d$value-mean(d$value)
  if(!key) {
    fit <- nlme::lme(value~a*b,random=~1|subject,data=d,method="REML")
    return(nlme::anova.lme(fit)["a:b","p-value"])
  }
  d$cell <- interaction(d$b,d$a)
  fit <- nlme::lme(value~cell,random=~1|subject,data=d,method="REML")
  K <- diag(2*k)[seq(2,2*k,2),]-diag(2*k)[seq(1,2*k,2),]
  K[,1] <- 0
  t <- drop(K%*%nlme::fixef(fit))/sqrt(diag(K%*%vcov(fit)%*%t(K)))
  p.adjust(2*pt(-abs(t),nlevels(d$subject)-2),"holm")[key]
}

# Balanced random-intercept REML has two independent variance estimates:
# one along the subject mean, one in its orthogonal complement. Constrain
# the intercept variance to be nonnegative, pooling at the boundary.
visit_complete <- function(n,B,d,sd,rho,key,alpha) {
  k <- length(d)
  df <- 2*(n-1)
  within <- sd^2*(1-rho)*rchisq(B,df*(k-1))/(df*(k-1))
  between <- sd^2*(1+(k-1)*rho)*rchisq(B,df)/df
  marginal <- (between+(k-1)*within)/k
  within <- pmin(within,marginal)
  diff <- matrix(rnorm(B*k),B)*sqrt(1-rho)+rnorm(B)*sqrt(rho)
  diff <- sweep(diff*sd*sqrt(2/n),2,d,"+")
  if(!key) {
    f <- n*rowSums((diff-rowMeans(diff))^2)/(2*(k-1)*within)
    return(pf(f,k-1,df*(k-1),lower.tail=FALSE)<=alpha)
  }
  p <- 2*pt(-abs(diff)/sqrt(2*marginal/n),df)
  apply(p,1,function(row) p.adjust(row,"holm")[key]<=alpha)
}

visit_core <- function(first,second,sd,rho,key,miss,drop,loss,target,alpha,fixed) plan_seed({
  d <- second-first
  k <- length(d)
  trial <- function(n,B) {
    # Include individual fits at each count. With no gaps the remaining
    # draws use the equivalent balanced REML sufficient statistics.
    fits <- if(miss) B else min(3L,B)
    direct <- replicate(fits,{
      x <- matrix(rnorm(2*n*k),2*n)*sqrt(1-rho)+rnorm(2*n)*sqrt(rho)
      x <- sd*x+rbind(matrix(first,n,k,byrow=TRUE),matrix(second,n,k,byrow=TRUE))
      # The first visit is always observed. An independent dropout at a
      # follow-up removes that and every later reading, retaining the rest.
      gaps <- matrix(runif(2*n*(k-1))<miss,2*n)
      if(drop && k>2) for(j in 2:(k-1)) gaps[,j] <- gaps[,j-1]|gaps[,j]
      x[cbind(FALSE,gaps)] <- NA_real_
      tryCatch(visit_fit(x,key)<=alpha,error=function(e) NA)
    })
    if(fits==B) direct else c(direct,visit_complete(n,B-fits,d,sd,rho,key,alpha))
  }
  effect <- if(key) abs(d[key])/sd else sqrt(sum((d-mean(d))^2)/(1-rho))/sd
  start <- 2*((qnorm(1-alpha/(2*if(key) k else 1))+qnorm(target))/effect)^2
  z <- plan_search(trial,start,target,fixed,500,miss>0)
  z$prepare <- ceiling(signif(z$n/(1-loss),14))
  z$total <- 2*z$prepare
  z
})

# For an all-required claim, every prespecified Welch test must reject.
# A common loss removes the same animal across measurements. Subsequent
# assay failures are independent. Batch labels encode incompatible tissue.
batch_trial <- function(n,B,d,sd,loss,fail,batch,rho,alpha) {
  k <- length(d)
  hit <- rep(TRUE,B)
  missing <- rep(FALSE,B)
  for(id in unique(batch)) {
    which_row <- which(batch==id)
    m <- length(which_row)
    corr <- diag(m)*(1-rho)+rho
    draw <- function() {
      values <- mvtnorm::rmvnorm(n*B,sigma=corr)
      shared <- runif(n*B)>=loss
      lapply(seq_len(m),function(i) {
        j <- which_row[i]
        x <- matrix(sd[j]*values[,i],B)
        keep <- matrix(shared & runif(n*B)>=fail[j],B)
        count <- rowSums(keep)
        avg <- rowSums(x*keep)/pmax(count,1)
        v <- rowSums((x-avg)^2*keep)/pmax(1,count*(count-1))
        list(mean=avg,var=v,n=count)
      })
    }
    a <- draw()
    b <- draw()
    for(i in seq_len(m)) {
      x <- a[[i]]
      y <- b[[i]]
      v <- x$var+y$var
      df <- v^2/(x$var^2/pmax(1,x$n-1)+y$var^2/pmax(1,y$n-1))
      p <- 2*pt(-abs(y$mean-x$mean+d[which_row[i]])/sqrt(v),df)
      unusable <- x$n<2 | y$n<2 | !is.finite(p)
      hit <- hit & p<=alpha
      missing <- missing | unusable
    }
  }
  hit[missing] <- NA
  hit
}

batch_core <- function(d,sd,days,share,loss,fail,rho,all_needed,target,alpha,fixed) {
  batch <- ifelse(share,paste0("day",days),paste0("separate",seq_along(d)))
  rows <- lapply(seq_along(d),function(i) sandhill_size_core(abs(d[i]),sd[i],FALSE,alpha,target,fixed))
  needed <- vapply(rows,function(r) r$n,0)
  prepare <- ceiling(signif(needed/((1-fail)*(1-loss)),14))
  groups <- unique(batch)
  allocated <- vapply(groups,function(id) max(prepare[batch==id]),0)
  z <- list(n=max(needed),power=min(vapply(rows,function(r) r$power,0)),
            fixed_power=min(vapply(rows,function(r) r$fixed_power,0)),
            mde=vapply(rows,function(r) r$mde,0))
  if(all_needed) {
    trial <- function(n,B) {
      # Bound memory regardless of the number of simulated animals.
      unlist(lapply(split(seq_len(B),ceiling(seq_len(B)/500)),function(chunk)
        batch_trial(n,length(chunk),d,sd,loss,fail,batch,rho,alpha)),use.names=FALSE)
    }
    if(length(groups)!=1) stop("Joint power needs one compatible batch. Plan separate collections individually.")
    if(max(prepare)>250 || fixed>250) stop("Joint simulation supports up to 250 per group.")
    z <- plan_seed(plan_search(trial,max(prepare),target,fixed,250,minimum=max(prepare)))
    allocated[] <- z$n
  }
  z$needed <- needed
  z$per_row <- prepare
  z$batch <- match(batch,groups)
  z$allocated <- unname(allocated)
  z$prepare <- sum(allocated)
  z$total <- 2*z$prepare
  z
}

size_visits <- function(a) {
  if(!identical(a$purpose,"next") || !identical(a$unit,"animal"))
    stop("Plan a new study with independent animals.")
  label <- function(x) {
    if(!is.character(x) || length(x)!=1 || !nzchar(trimws(x))) stop("Give each measurement a name and include a source.")
    trimws(x)
  }
  source <- label(a$source)
  pct <- function(x) size_number(x,"the loss percentage",100,TRUE)/100
  whole <- function(x,what,upper,lower=0) {
    y <- size_number(x,what,upper+1,TRUE)
    if(y!=floor(y) || y<lower) stop(paste("Check",what))
    y
  }
  target <- size_number(a$power,"power",100)/100
  alpha <- size_number(a$alpha,"alpha",50)/100
  if(alpha<.0001 || target<=.5 || target>.99) stop("Use alpha of at least 0.01% and power above 50% through 99%.")
  fixed <- whole(a$fixed,"available count (3 to 500)",500,3)
  loss <- pct(a$loss)
  common <- list(loss=loss,target=target,alpha=alpha,fixed=fixed)
  sim <- c("plan_seed","plan_interval","plan_search")
  correlation <- function() size_number(a$rho,"correlation (0 to less than 1)",1,TRUE)
  if(identical(a$design,"visits")) {
    outcome <- label(a$outcome)
    series <- function(x) {
      v <- suppressWarnings(as.numeric(head(strsplit(paste0(x,",."),",",fixed=TRUE)[[1]],-1)))
      if(!length(v) %in% 2:8 || any(!is.finite(v))) stop("Enter two to eight numbers in day order.")
      v
    }
    days <- series(a$days)
    if(any(days<0 | days!=floor(days)) || any(diff(days)<=0)) stop("Use increasing whole days from day 0 or later.")
    first <- series(a$first)
    second <- series(a$second)
    if(length(first)!=length(days) || length(second)!=length(days)) stop("Give one mean per group for each day.")
    key <- switch(a$focus,pace=0,day=match(whole(a$key_day,"the main day",max(days)),days),NA_integer_)
    delta <- second-first
    if(is.na(key) || if(key) delta[key]==0 else diff(range(delta))==0)
      stop("Choose a measured day with a difference, or two paths with different changes.")
    if(!isTRUE(a$gaps %in% c("none","single","drop"))) stop("Deaths and outcome-related gaps need another analysis.")
    miss <- if(a$gaps=="none") 0 else pct(a$miss)
    sd <- size_number(a$sd,"SD")
    rho <- correlation()
    args <- c(list(first=first,second=second,sd=sd,rho=rho,key=key,miss=miss,drop=a$gaps=="drop"),common)
    z <- do.call(visit_core,args)
    z$test <- if(key) sprintf("Day %g · two-sided group difference with Holm across all days",days[key]) else
      "Group by day interaction · different recovery paths"
    z$summary <- sprintf("Days %s. Group 1 means %s. Group 2 means %s. Common SD %g, correlation %g, SD of a change %.3g.",
      a$days,a$first,a$second,sd,rho,visit_change_sd(sd,rho))
    z$assumptions <- sprintf("Random intercept by animal (nlme, REML). First visit observed. %.2f%% %s per later visit. %.2f%% lost before follow-up.",
       100*miss,if(a$gaps=="drop") "independent withdrawal" else "independent missed readings",100*loss)
    z$reverse <- sprintf("With %d per group entering follow-up, estimated power is %.2f%%.",fixed,100*z$fixed_power)
    z$allocation <- sprintf("Start follow-up with %d per group · %.2f%% estimated power",z$n,100*z$power)
    functions <- c(sim,"visit_complete","visit_fit","visit_core")
    title <- outcome
  } else {
    count <- whole(a$count,"number of measurements",4,2)
    field <- function(name,fn,prototype=0) vapply(seq_len(count),function(i) fn(a[[paste0(name,i)]]),prototype)
    names <- field("name",label,"")
    if(anyDuplicated(names)) stop("Give measurements different names.")
    days <- field("day",function(x) whole(x,"collection day",3650))
    tissue <- field("use",label,"")
    if(any(!tissue %in% c("share","separate"))) stop("Confirm whether tissue can be shared for every measurement.")
    fail <- field("fail",pct)
    sd <- field("spread",function(x) size_number(x,"each SD"))
    d <- field("diff",function(x) {
      y <- suppressWarnings(as.numeric(x))
      if(length(y)!=1 || !is.finite(y) || y==0) stop("Enter a nonzero difference for each measurement.")
      y
    })
    if(!isTRUE(a$goal %in% c("each","all"))) stop("Choose the power goal.")
    joint <- a$goal=="all"
    rho <- if(joint) correlation() else 0
    args <- c(list(d=d,sd=sd,days=days,share=tissue=="share",fail=fail,rho=rho,all_needed=joint),common)
    z <- do.call(batch_core,args)
    z$test <- if(joint) "All differences required · joint Welch simulation" else "Separate two-sided Welch tests · one power target per measurement"
    z$summary <- paste(sprintf("%s (day %d, batch %d): difference %g, SD %g, %.2f%% assay loss. Analyse %d, prepare %d per group.",
       names,days,z$batch,d,sd,100*fail,z$needed,z$per_row),collapse=" ")
    z$allocation <- paste(sprintf("Batch %d: prepare %d per group.",seq_along(z$allocated),z$allocated),collapse=" ")
    z$assumptions <- paste(sprintf("Shared loss %.2f%%, counted once.",100*loss),if(joint)
      sprintf("All tests must reject. Within-animal correlation %g. Assay losses independent. Joint power %.2f%%.",rho,100*z$power) else
      "Each target assumes the required evaluable count. No joint power or family-wide claim.")
    z$reverse <- if(joint) sprintf("With %d starting per group, joint power is %.2f%%.",fixed,100*z$fixed_power) else
      sprintf("With %d evaluable per group, minimum power %.2f%%. Detectable differences: %s.",fixed,100*z$fixed_power,
        paste(sprintf("%s %.3g",names,z$mde),collapse=", "))
    functions <- c(sim,"sandhill_size_core","batch_trial","batch_core")
    title <- paste(names,collapse=", ")
  }
  if(!is.finite(z$total) || z$total>1e7) stop("Check the expected losses.")
  z$multi_measure <- TRUE
  extra <- if(is.null(z$evidence)) "" else paste(z$evidence,"L'Ecuyer-CMRG, seed 1831 plus group size and 10000 for confirmation.")
  z$methods <- paste(sprintf("For %s we planned two independent groups (alpha %g, target power %.1f%%).",title,alpha,100*target),
    paste0(z$test,"."),z$summary,sprintf("Source: %s.",source),z$assumptions,z$allocation,
    sprintf("Prepare %d per group, %d animals total.",z$prepare,z$total),extra,"ARRIVE 2.0 item 2, NC3Rs EDA.")
  defs <- vapply(functions,function(key) paste(key,"<-",paste(deparse(get(key)),collapse="\n")),"")
  z$code <- paste0("local({\n",paste(defs,collapse="\n"),"\ndo.call(",tail(functions,1),",",
                   paste(capture.output(dput(args)),collapse="\n"),")\n})")
  list(sentence=sprintf("Prepare %d per group, %d animals total.",z$prepare,z$total),facts=z)
}
